// SPDX-License-Identifier: GPL-2.0
// ASUS_FULLCONE_NAT1 - IPv4 UDP full cone (NAT1) xtables target.
// Copyright (c) 2026 asus-fullcone-nat1 contributors

#include <linux/kernel.h>
#include <linux/module.h>
#include <linux/init.h>
#include <linux/printk.h>
#include <linux/types.h>
#include <linux/in.h>
#include <linux/byteorder/generic.h>
#include <linux/list.h>
#include <linux/hashtable.h>
#include <linux/slab.h>
#include <linux/spinlock.h>
#include <linux/jiffies.h>
#include <linux/timer.h>
#include <linux/rcupdate.h>
#include <linux/netdevice.h>
#include <linux/inetdevice.h>
#include <linux/proc_fs.h>
#include <linux/seq_file.h>
#include <linux/netfilter.h>
#include <linux/netfilter_ipv4.h>
#include <linux/netfilter/x_tables.h>
#include <net/netfilter/nf_conntrack.h>
#include <net/netfilter/nf_conntrack_core.h>
#include <net/netfilter/nf_conntrack_tuple.h>
#include <net/netfilter/nf_conntrack_zones.h>
#include <net/netfilter/nf_nat.h>
#include <net/net_namespace.h>

#define FCN_TARGET_NAME "ASUS_FULLCONE_NAT1"
#define FCN_PROC_NAME "asus_fullcone_nat1_mappings"

#define FCN_HASH_BITS 10
#define FCN_PORT_MIN 1024
#define FCN_PORT_MAX 65535
#define FCN_GC_INTERVAL_MS 5000
#define FCN_PEER_GRACE_MS 2000

struct fcn_peer {
	struct list_head node;
	struct nf_conntrack_tuple tuple;
	u16 zone_id;
	unsigned long added;
};

struct fcn_mapping {
	struct hlist_node local_node;
	struct hlist_node public_node;
	struct net *net;
	int ifindex;
	__be32 local_ip;
	__be32 public_ip;
	u16 local_port;
	u16 public_port;
	u16 zone_id;
	struct list_head peers;
};

static DEFINE_HASHTABLE(fcn_local_table, FCN_HASH_BITS);
static DEFINE_HASHTABLE(fcn_public_table, FCN_HASH_BITS);
static DEFINE_SPINLOCK(fcn_lock);
static struct proc_dir_entry *fcn_proc;
static struct timer_list fcn_gc_timer;

static u16 fcn_peer_zone_id(const struct nf_conn *ct)
{
#ifdef CONFIG_NF_CONNTRACK_ZONES
	return nf_ct_zone_id(nf_ct_zone(ct), IP_CT_DIR_ORIGINAL);
#else
	return NF_CT_DEFAULT_ZONE_ID;
#endif
}

static u32 fcn_mix_local(const struct net *net, int ifindex, __be32 ip,
			 u16 port, u16 zone_id)
{
	u32 h = (u32)(unsigned long)net;

	h = (h >> 4) ^ ((u32)(u16)ifindex << 16) ^ (u32)port;
	h *= 0x9e3779b1u;
	h ^= (__force u32)ip;
	h ^= (u32)zone_id << 8;
	return h;
}

static u32 fcn_mix_public(const struct net *net, int ifindex, u16 port,
			  u16 zone_id)
{
	u32 h = (u32)(unsigned long)net;

	h = (h >> 4) ^ (((u32)(u16)ifindex) << 16) ^ (u32)port;
	h *= 0x85ebca6bu;
	h ^= (u32)zone_id;
	return h;
}

static struct fcn_mapping *fcn_find_local_locked(const struct net *net,
						 int ifindex, __be32 ip,
						 u16 port, u16 zone_id)
{
	struct fcn_mapping *m;
	u32 key = fcn_mix_local(net, ifindex, ip, port, zone_id);

	hash_for_each_possible(fcn_local_table, m, local_node, key) {
		if (m->net == net && m->ifindex == ifindex &&
		    m->local_ip == ip && m->local_port == port &&
		    m->zone_id == zone_id)
			return m;
	}
	return NULL;
}

static struct fcn_mapping *fcn_find_public_locked(const struct net *net,
						  int ifindex, u16 port,
						  u16 zone_id)
{
	struct fcn_mapping *m;
	u32 key = fcn_mix_public(net, ifindex, port, zone_id);

	hash_for_each_possible(fcn_public_table, m, public_node, key) {
		if (m->net == net && m->ifindex == ifindex &&
		    m->public_port == port && m->zone_id == zone_id)
			return m;
	}
	return NULL;
}

static void fcn_destroy_mapping_locked(struct fcn_mapping *m)
{
	struct fcn_peer *peer, *tmp;

	hash_del(&m->local_node);
	hash_del(&m->public_node);
	list_for_each_entry_safe(peer, tmp, &m->peers, node) {
		list_del(&peer->node);
		kfree(peer);
	}
	kfree(m);
}

static bool fcn_peer_alive_locked(const struct fcn_peer *peer,
				  struct net *net, unsigned long now)
{
	struct nf_conntrack_zone zone;
	struct nf_conntrack_tuple_hash *hash;

	if (time_before(now,
			peer->added + msecs_to_jiffies(FCN_PEER_GRACE_MS)))
		return true;

	nf_ct_zone_init(&zone, peer->zone_id, NF_CT_ZONE_DIR_ORIG, 0);
	hash = nf_conntrack_find_get(net, &zone, &peer->tuple);
	if (!hash)
		return false;
	nf_ct_put(nf_ct_tuplehash_to_ctrack(hash));
	return true;
}

static bool fcn_prune_mapping_locked(struct fcn_mapping *m, unsigned long now)
{
	struct fcn_peer *peer, *tmp;
	bool alive = false;

	list_for_each_entry_safe(peer, tmp, &m->peers, node) {
		if (fcn_peer_alive_locked(peer, m->net, now)) {
			alive = true;
		} else {
			list_del(&peer->node);
			kfree(peer);
		}
	}
	if (!alive) {
		fcn_destroy_mapping_locked(m);
		return false;
	}
	return true;
}

static u16 fcn_pick_public_port_locked(struct net *net, int ifindex,
				       u16 preferred, u16 zone_id)
{
	u32 port;

	if (preferred >= FCN_PORT_MIN &&
	    !fcn_find_public_locked(net, ifindex, preferred, zone_id))
		return preferred;

	for (port = FCN_PORT_MIN; port <= FCN_PORT_MAX; port++) {
		if (!fcn_find_public_locked(net, ifindex, (u16)port, zone_id))
			return (u16)port;
	}

	return 0;
}

static struct fcn_mapping *fcn_create_mapping_locked(struct net *net,
						     int ifindex,
						     __be32 local_ip,
						     __be32 public_ip,
						     u16 local_port,
						     u16 public_port,
						     u16 zone_id)
{
	struct fcn_mapping *m;

	m = kzalloc(sizeof(*m), GFP_ATOMIC);
	if (!m)
		return NULL;

	INIT_LIST_HEAD(&m->peers);
	m->net = net;
	m->ifindex = ifindex;
	m->local_ip = local_ip;
	m->public_ip = public_ip;
	m->local_port = local_port;
	m->public_port = public_port;
	m->zone_id = zone_id;

	hash_add(fcn_local_table, &m->local_node,
		 fcn_mix_local(net, ifindex, local_ip, local_port, zone_id));
	hash_add(fcn_public_table, &m->public_node,
		 fcn_mix_public(net, ifindex, public_port, zone_id));
	return m;
}

static struct fcn_peer *fcn_alloc_peer(const struct nf_conn *ct, u16 zone_id)
{
	struct fcn_peer *peer;

	peer = kmalloc(sizeof(*peer), GFP_ATOMIC);
	if (!peer)
		return NULL;

	memcpy(&peer->tuple, &ct->tuplehash[IP_CT_DIR_ORIGINAL].tuple,
	       sizeof(peer->tuple));
	peer->zone_id = zone_id;
	peer->added = jiffies;
	INIT_LIST_HEAD(&peer->node);
	return peer;
}

static void fcn_attach_peer_locked(struct fcn_mapping *m, struct fcn_peer *peer)
{
	struct fcn_peer *existing;

	list_for_each_entry(existing, &m->peers, node) {
		if (nf_ct_tuple_equal(&existing->tuple, &peer->tuple)) {
			kfree(peer);
			return;
		}
	}
	list_add_tail(&peer->node, &m->peers);
}

struct fcn_proc_row {
	__be32 src_ip;
	__be32 dst_ip;
	u16 src_port;
	u16 dst_port;
	u16 public_port;
	int ifindex;
};

static int fcn_proc_show(struct seq_file *seq, void *v)
{
	struct fcn_mapping *m;
	struct fcn_peer *peer;
	struct fcn_proc_row *rows = NULL;
	unsigned long total = 0;
	unsigned long n = 0;
	int bucket;

	(void)v;

	spin_lock_bh(&fcn_lock);
	hash_for_each(fcn_public_table, bucket, m, public_node) {
		list_for_each_entry(peer, &m->peers, node)
			total++;
	}
	spin_unlock_bh(&fcn_lock);

	if (!total)
		return 0;

	rows = kcalloc(total, sizeof(*rows), GFP_KERNEL);
	if (!rows) {
		pr_warn("xt_" FCN_TARGET_NAME ": out of memory while reading mappings\n");
		return -ENOMEM;
	}

	spin_lock_bh(&fcn_lock);
	hash_for_each(fcn_public_table, bucket, m, public_node) {
		list_for_each_entry(peer, &m->peers, node) {
			if (n >= total)
				break;
			rows[n].src_ip = peer->tuple.src.u3.ip;
			rows[n].dst_ip = peer->tuple.dst.u3.ip;
			rows[n].src_port = peer->tuple.src.u.udp.port;
			rows[n].dst_port = peer->tuple.dst.u.udp.port;
			rows[n].public_port = m->public_port;
			rows[n].ifindex = m->ifindex;
			n++;
		}
	}
	spin_unlock_bh(&fcn_lock);

	for (bucket = 0; bucket < (int)n; bucket++) {
		seq_printf(seq, "%pI4 %u %pI4 %u %u %d\n",
			   &rows[bucket].src_ip,
			   (unsigned int)be16_to_cpu(rows[bucket].src_port),
			   &rows[bucket].dst_ip,
			   (unsigned int)be16_to_cpu(rows[bucket].dst_port),
			   (unsigned int)rows[bucket].public_port,
			   rows[bucket].ifindex);
	}
	kfree(rows);
	return 0;
}

static int fcn_proc_open(struct inode *inode, struct file *file)
{
	return single_open(file, fcn_proc_show, NULL);
}

static const struct file_operations fcn_proc_fops = {
	.owner = THIS_MODULE,
	.open = fcn_proc_open,
	.read = seq_read,
	.llseek = seq_lseek,
	.release = single_release,
};

static __be32 fcn_device_ip(const struct net_device *dev)
{
	struct in_device *in_dev;
	__be32 ip = 0;

	if (!dev)
		return 0;

	rcu_read_lock();
	in_dev = __in_dev_get_rcu(dev);
	if (in_dev && in_dev->ifa_list)
		ip = in_dev->ifa_list->ifa_local;
	rcu_read_unlock();
	return ip;
}

static void fcn_gc_timer_fn(struct timer_list *timer)
{
	struct fcn_mapping *m;
	struct hlist_node *tmp;
	unsigned long now = jiffies;
	int bucket;

	(void)timer;

	spin_lock_bh(&fcn_lock);
	hash_for_each_safe(fcn_public_table, bucket, tmp, m, public_node)
		fcn_prune_mapping_locked(m, now);
	spin_unlock_bh(&fcn_lock);

	mod_timer(&fcn_gc_timer,
		  jiffies + msecs_to_jiffies(FCN_GC_INTERVAL_MS));
}

static unsigned int fcn_target(struct sk_buff *skb,
			       const struct xt_action_param *par)
{
	enum ip_conntrack_info ctinfo;
	const struct nf_conntrack_tuple *orig;
	struct nf_nat_range2 range;
	struct nf_conn *ct;
	struct net *net;
	unsigned int hook;
	u16 zone_id;

	ct = nf_ct_get(skb, &ctinfo);
	if (!ct)
		return XT_CONTINUE;

	orig = &ct->tuplehash[IP_CT_DIR_ORIGINAL].tuple;
	if (orig->dst.protonum != IPPROTO_UDP)
		return XT_CONTINUE;

	hook = xt_hooknum(par);
	if (hook != NF_INET_PRE_ROUTING && hook != NF_INET_POST_ROUTING)
		return XT_CONTINUE;

	net = nf_ct_net(ct);
	zone_id = fcn_peer_zone_id(ct);

	memset(&range, 0, sizeof(range));
	range.flags = NF_NAT_RANGE_MAP_IPS | NF_NAT_RANGE_PROTO_SPECIFIED;

	if (hook == NF_INET_POST_ROUTING) {
		const struct net_device *out = xt_out(par);
		struct fcn_mapping *mapping;
		struct fcn_peer *peer;
		__be32 local_ip = orig->src.u3.ip;
		__be32 snat_ip;
		u16 local_port = be16_to_cpu(orig->src.u.udp.port);
		u16 public_port;
		int ifindex;
		bool created = false;
		unsigned long now = jiffies;
		unsigned int verdict;

		if (!out)
			return XT_CONTINUE;

		snat_ip = fcn_device_ip(out);
		if (!snat_ip)
			return XT_CONTINUE;
		ifindex = out->ifindex;

		spin_lock_bh(&fcn_lock);

		mapping = fcn_find_local_locked(net, ifindex, local_ip, local_port,
						zone_id);
		if (mapping && !fcn_prune_mapping_locked(mapping, now))
			mapping = NULL;

		if (!mapping) {
			public_port = fcn_pick_public_port_locked(net, ifindex,
								  local_port,
								  zone_id);
			if (!public_port) {
				spin_unlock_bh(&fcn_lock);
				return XT_CONTINUE;
			}
			mapping = fcn_create_mapping_locked(net, ifindex, local_ip,
							    snat_ip, local_port,
							    public_port, zone_id);
			if (!mapping) {
				spin_unlock_bh(&fcn_lock);
				return NF_DROP;
			}
			created = true;
		} else {
			public_port = mapping->public_port;
		}

		peer = fcn_alloc_peer(ct, zone_id);
		if (!peer) {
			if (created)
				fcn_destroy_mapping_locked(mapping);
			spin_unlock_bh(&fcn_lock);
			return NF_DROP;
		}

		range.min_addr.ip = snat_ip;
		range.max_addr.ip = snat_ip;
		range.min_proto.udp.port = cpu_to_be16(public_port);
		range.max_proto.udp.port = cpu_to_be16(public_port);

		verdict = nf_nat_setup_info(ct, &range, NF_NAT_MANIP_SRC);
		if (verdict == NF_ACCEPT) {
			mapping->public_ip = snat_ip;
			fcn_attach_peer_locked(mapping, peer);
		} else {
			kfree(peer);
			if (created)
				fcn_destroy_mapping_locked(mapping);
		}

		spin_unlock_bh(&fcn_lock);
		return verdict;
	}

	{
		struct net_device *dst_dev;
		struct fcn_mapping *mapping;
		struct fcn_peer *peer;
		__be32 local_ip;
		u16 local_port;
		u16 public_port = be16_to_cpu(orig->dst.u.udp.port);
		int ifindex;
		unsigned int verdict;

		dst_dev = ip_dev_find(net, orig->dst.u3.ip);
		if (!dst_dev)
			return XT_CONTINUE;
		ifindex = dst_dev->ifindex;
		dev_put(dst_dev);

		spin_lock_bh(&fcn_lock);
		mapping = fcn_find_public_locked(net, ifindex, public_port,
						zone_id);
		if (!mapping || mapping->public_ip != orig->dst.u3.ip ||
		    !fcn_prune_mapping_locked(mapping, jiffies)) {
			spin_unlock_bh(&fcn_lock);
			return XT_CONTINUE;
		}

		peer = fcn_alloc_peer(ct, zone_id);
		if (!peer) {
			spin_unlock_bh(&fcn_lock);
			return NF_DROP;
		}

		local_ip = mapping->local_ip;
		local_port = mapping->local_port;
		range.min_addr.ip = local_ip;
		range.max_addr.ip = local_ip;
		range.min_proto.udp.port = cpu_to_be16(local_port);
		range.max_proto.udp.port = cpu_to_be16(local_port);

		verdict = nf_nat_setup_info(ct, &range, NF_NAT_MANIP_DST);
		if (verdict == NF_ACCEPT)
			fcn_attach_peer_locked(mapping, peer);
		else
			kfree(peer);

		spin_unlock_bh(&fcn_lock);
		return verdict;
	}
}

static int fcn_check(const struct xt_tgchk_param *par)
{
	const struct nf_nat_ipv4_multi_range_compat *mr = par->targinfo;

	if (mr && mr->rangesize != 1) {
		pr_warn("xt_" FCN_TARGET_NAME ": only a single range is supported\n");
		return -EINVAL;
	}
	return nf_ct_netns_get(par->net, par->family);
}

static void fcn_destroy_rule(const struct xt_tgdtor_param *par)
{
	nf_ct_netns_put(par->net, par->family);
}

static struct xt_target fcn_target_reg[] __read_mostly = {
	{
		.name		= FCN_TARGET_NAME,
		.family		= NFPROTO_IPV4,
		.revision	= 0,
		.target		= fcn_target,
		.targetsize	= sizeof(struct nf_nat_ipv4_multi_range_compat),
		.table		= "nat",
		.hooks		= (1 << NF_INET_PRE_ROUTING) |
				  (1 << NF_INET_POST_ROUTING),
		.checkentry	= fcn_check,
		.destroy	= fcn_destroy_rule,
		.me		= THIS_MODULE,
	},
};

static void fcn_net_exit(struct net *net)
{
	struct fcn_mapping *m;
	struct hlist_node *tmp;
	int bucket;

	spin_lock_bh(&fcn_lock);
	hash_for_each_safe(fcn_public_table, bucket, tmp, m, public_node) {
		if (m->net == net)
			fcn_destroy_mapping_locked(m);
	}
	spin_unlock_bh(&fcn_lock);
}

static struct pernet_operations fcn_net_ops = {
	.exit = fcn_net_exit,
};

static int __init fcn_init(void)
{
	int ret;

	ret = register_pernet_subsys(&fcn_net_ops);
	if (ret)
		return ret;

	ret = xt_register_targets(fcn_target_reg, ARRAY_SIZE(fcn_target_reg));
	if (ret) {
		unregister_pernet_subsys(&fcn_net_ops);
		return ret;
	}

	fcn_proc = proc_create(FCN_PROC_NAME, 0444, NULL, &fcn_proc_fops);
	if (!fcn_proc)
		pr_warn("xt_" FCN_TARGET_NAME ": unable to create /proc/%s\n",
			FCN_PROC_NAME);

	timer_setup(&fcn_gc_timer, fcn_gc_timer_fn, 0);
	mod_timer(&fcn_gc_timer,
		  jiffies + msecs_to_jiffies(FCN_GC_INTERVAL_MS));
	return 0;
}

static void __exit fcn_exit(void)
{
	struct fcn_mapping *m;
	struct hlist_node *tmp;
	int bucket;

	del_timer_sync(&fcn_gc_timer);
	if (fcn_proc) {
		proc_remove(fcn_proc);
		fcn_proc = NULL;
	}

	xt_unregister_targets(fcn_target_reg, ARRAY_SIZE(fcn_target_reg));

	spin_lock_bh(&fcn_lock);
	hash_for_each_safe(fcn_public_table, bucket, tmp, m, public_node)
		fcn_destroy_mapping_locked(m);
	spin_unlock_bh(&fcn_lock);

	unregister_pernet_subsys(&fcn_net_ops);
}

module_init(fcn_init);
module_exit(fcn_exit);

MODULE_LICENSE("GPL");
MODULE_AUTHOR("asus-fullcone-nat1 contributors");
MODULE_DESCRIPTION("ASUS Full Cone NAT (NAT1) target for IPv4 UDP");
MODULE_ALIAS("ipt_" FCN_TARGET_NAME);
MODULE_VERSION("2.0.0");
