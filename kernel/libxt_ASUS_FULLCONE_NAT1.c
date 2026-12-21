// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Minimal self-written iptables target for ASUS_FULLCONE_NAT1
// (iptables 1.4.15 / libxtables.so.7, 32-bit ARM soft-float).

#include <stdio.h>
#include <xtables.h>
#include <linux/netfilter/nf_nat.h>

static void asus_fullcone_nat1_help(void)
{
	printf("ASUS_FULLCONE_NAT1 target: no options supported\n");
}

static void asus_fullcone_nat1_init(struct xt_entry_target *target)
{
	struct nf_nat_ipv4_multi_range_compat *mr;

	mr = (struct nf_nat_ipv4_multi_range_compat *)target->data;
	mr->rangesize = 1;
}

static void asus_fullcone_nat1_print(const void *ip,
			      const struct xt_entry_target *target, int numeric)
{
	(void)ip;
	(void)target;
	(void)numeric;
}

static void asus_fullcone_nat1_save(const void *ip,
			     const struct xt_entry_target *target)
{
	(void)ip;
	(void)target;
}

static struct xtables_target asus_fullcone_nat1_target = {
	.name = "ASUS_FULLCONE_NAT1",
	.version = XTABLES_VERSION,
	.family = NFPROTO_IPV4,
	.size = XT_ALIGN(sizeof(struct nf_nat_ipv4_multi_range_compat)),
	.userspacesize = XT_ALIGN(sizeof(struct nf_nat_ipv4_multi_range_compat)),
	.help = asus_fullcone_nat1_help,
	.init = asus_fullcone_nat1_init,
	.print = asus_fullcone_nat1_print,
	.save = asus_fullcone_nat1_save,
};

void _init(void)
{
	xtables_register_target(&asus_fullcone_nat1_target);
}
