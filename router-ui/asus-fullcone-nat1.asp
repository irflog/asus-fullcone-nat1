<!DOCTYPE html PUBLIC "-//W3C//DTD XHTML 1.0 Transitional//EN" "http://www.w3.org/TR/xhtml1/DTD/xhtml1-transitional.dtd">
<html xmlns="http://www.w3.org/1999/xhtml">
<head>
<meta http-equiv="X-UA-Compatible" content="IE=Edge" />
<meta http-equiv="Content-Type" content="text/html; charset=utf-8" />
<meta http-equiv="Cache-Control" content="no-cache, no-store, must-revalidate" />
<meta http-equiv="Pragma" content="no-cache" />
<meta http-equiv="Expires" content="-1" />
<title data-en="ASUS Router Full Cone (NAT1) Plugin">华硕路由器 Full Cone（NAT1）插件</title>
<link rel="stylesheet" type="text/css" href="/index_style.css" />
<link rel="stylesheet" type="text/css" href="/form_style.css" />
<script type="text/javascript" src="/js/jquery.js"></script>
<script type="text/javascript" src="/state.js"></script>
<script type="text/javascript" src="/general.js"></script>
<script type="text/javascript" src="/popup.js"></script>
<script type="text/javascript" src="/help.js"></script>
<script type="text/javascript">
var customSettings = <% get_custom_settings(); %>;
var fcPreferredLang = '<% nvram_get("preferred_lang"); %>';
var fcEN = /^en/i.test(fcPreferredLang);
var fcFullconeState = null;
var fcFormDirty = false;
var fcSubmitting = false;
var fcPollTimer = null;

var FC_DEFAULT_STUN = "stun.cloudflare.com:3478,stun.l.google.com:19302,stun.qq.com:3478";

function fcById(id) { return document.getElementById(id); }

function fcT(zh, en) { return fcEN ? en : zh; }

function fcEsc(s) {
    return String(s == null ? "" : s).replace(/[&<>"']/g, function (c) {
        return {"&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;"}[c];
    });
}

function fcFmtBytes(n) {
    n = Number(n) || 0;
    if (n < 1024) return n + " B";
    if (n < 1048576) return (n / 1024).toFixed(1) + " KB";
    if (n < 1073741824) return (n / 1048576).toFixed(2) + " MB";
    return (n / 1073741824).toFixed(2) + " GB";
}

function fcFmtTime(ts) {
    if (!ts) return "-";
    try { return new Date(Number(ts) * 1000).toLocaleString(); } catch (e) { return String(ts); }
}

function fcActionLabel(action) {
    var labels = {
        save: fcT("保存并应用", "Save & apply"),
        reapply: fcT("重新应用规则", "Reapply rules"),
        recover: fcT("清理残留规则", "Clean residual rules"),
        stun: fcT("重测上游 NAT", "Retest upstream NAT"),
        enable: fcT("开启", "Enable"),
        disable: fcT("关闭", "Disable"),
        import: fcT("导入配置", "Import config"),
        reset: fcT("恢复默认", "Reset defaults")
    };
    return labels[action] || action || "-";
}

function fcTrBackendMessage(msg) {
    if (!msg) return "";
    var s = String(msg);
    if (/[一-鿿]/.test(s)) return s;
    var exact = {
        "Running": "执行中",
        "Saved and applied": "保存并应用完成",
        "Rules reapplied": "规则已重新应用",
        "Residual rules cleaned": "残留规则已清理",
        "Upstream NAT rechecked": "上游 NAT 已重新探测",
        "Full Cone NAT enabled": "Full Cone NAT 已开启",
        "Full Cone NAT disabled": "Full Cone NAT 已关闭",
        "Configuration imported": "配置已导入",
        "Configuration reset to defaults": "配置已恢复默认",
        "Done": "完成",
        "Waiting for probe": "等待探测",
        "Not ready": "未就绪",
        "iptables command not found": "未找到 iptables 命令",
        "insmod command not found": "未找到 insmod 命令",
        "Rule monitor failed to start": "规则监控启动失败",
        "Too many devices (max 256)": "设备数量过多（最多 256 个）",
        "At most 8 extra LAN subnets are allowed": "最多允许 8 个额外 LAN 子网",
        "Interval must be between 2 and 3600 seconds": "轮询间隔必须在 2 到 3600 秒之间",
        "Full Cone NAT is not enabled; turn it on first": "当前未开启全锥形 NAT，请先开启",
        "Conflicting Full Cone / acceleration rules detected; disable other plugins first": "检测到其他 Full Cone / 加速规则，可能冲突，请先停用其他插件",
        "Conflicting Full Cone / acceleration rules detected": "检测到其他 Full Cone / 加速规则",
        "Primary WAN is disabled or not configured": "主 WAN 已禁用或未配置",
        "Primary WAN is not ready (no default route)": "主 WAN 尚未就绪（无默认路由）",
        "WAN has not obtained an IPv4 address yet": "WAN 尚未获取 IPv4 地址",
        "Unable to determine the primary LAN subnet": "无法确定主 LAN 子网",
        "Primary LAN subnet overlaps the WAN subnet; cannot apply rules": "主 LAN 子网与 WAN 子网重叠，无法应用规则",
        "Primary LAN subnet overlaps the WAN subnet": "主 LAN 子网与 WAN 子网重叠",
        "Using firmware built-in ASUS_FULLCONE_NAT1 target": "使用固件内建 ASUS_FULLCONE_NAT1 target",
        "xt_ASUS_FULLCONE_NAT1.ko not found and firmware has no built-in ASUS_FULLCONE_NAT1 target": "未找到 xt_ASUS_FULLCONE_NAT1.ko，且固件未内建 ASUS_FULLCONE_NAT1 target",
        "Missing ABI marker xt_ASUS_FULLCONE_NAT1.abi; refusing to load kernel module": "缺少 ABI 标记文件 xt_ASUS_FULLCONE_NAT1.abi，拒绝自动加载内核模块",
        "Invalid ABI marker file or missing version_fnv": "ABI 标记文件格式无效或缺少 version_fnv",
        "Unable to read running kernel config; refusing to load unverified module": "无法读取当前内核配置，拒绝加载未验证模块",
        "Kernel config fingerprint mismatch; module may be incompatible": "内核配置指纹不匹配，模块可能与此固件不兼容",
        "Unable to read running kernel build fingerprint; refusing to load module": "无法读取当前内核构建指纹，拒绝加载未验证模块",
        "Kernel build fingerprint mismatch; module may be incompatible": "内核构建指纹不匹配，模块可能与此固件不兼容",
        "Kernel release, config and build fingerprint match": "内核版本、配置与构建指纹匹配",
        "xt_ASUS_FULLCONE_NAT1.ko loaded but the ASUS_FULLCONE_NAT1 target was not registered": "已加载 xt_ASUS_FULLCONE_NAT1.ko，但 ASUS_FULLCONE_NAT1 target 未注册",
        "This firmware lacks the ASUS_FULLCONE_NAT1 kernel acceleration component (ASUS_FULLCONE_NAT1 is not in /proc/net/ip_tables_targets); Full Cone NAT cannot be enabled without the matching xt_ASUS_FULLCONE_NAT1 module and iptables extension": "当前固件缺少 ASUS_FULLCONE_NAT1 内核加速组件（/proc/net/ip_tables_targets 中没有 ASUS_FULLCONE_NAT1），无法开启 Full Cone NAT；需要安装匹配内核的 xt_ASUS_FULLCONE_NAT1 模块及 iptables 扩展",
        "WAN has a public IPv4 address; no upstream NAT": "WAN 为公网 IPv4，上游无 NAT",
        "Upstream NAT detected (only one STUN response; cannot classify symmetric/cone)": "上游存在 NAT（仅获得一个 STUN 响应，无法区分对称/锥形）",
        "Unable to create UDP socket; upstream NAT probe failed": "无法创建 UDP 套接字，上游 NAT 探测失败",
        "Check that the WAN can reach external UDP 3478/19302, or change the STUN servers": "检查 WAN 是否可访问外部 UDP 3478/19302，或更换 STUN 服务器",
        "Add more STUN servers or re-test to improve accuracy": "增加 STUN 服务器或重测可提高判断准确度",
        "Port-forward TCP/UDP services on the router, or use public IPv6": "可在路由器端口转发中映射 TCP/UDP 服务，或使用公网 IPv6",
        "NAT1 improves UDP hole punching; public inbound services still need a public IP, IPv6, or a relay": "NAT1 可改善 UDP 打洞；公网入站服务仍需公网 IP 或 IPv6/中转",
        "Upstream is symmetric NAT and P2P/UDP traversal is difficult; consider public IPv4, IPv6, or a VPS relay": "上游为对称型 NAT，P2P/UDP 穿透困难；建议公网 IPv4、IPv6 或 VPS 中转"
    };
    if (exact[s]) return exact[s];
    var rules = [
        [/^Invalid device address: (.*) \(only IPv4 or MAC addresses are supported\)$/, "无效的设备地址：$1（仅支持 IPv4 或 MAC 地址）"],
        [/^Invalid LAN subnet: (.*) \(example: 192\.168\.2\.0\/24\)$/, "无效的 LAN 子网：$1（示例：192.168.2.0/24）"],
        [/^Invalid LAN subnet: (.*) \(only private IPv4 subnets with prefix 8-32 are supported\)$/, "无效的 LAN 子网：$1（仅支持前缀 8-32 的私有 IPv4 子网）"],
        [/^Invalid scope mode: (.*)$/, "无效的生效范围：$1"],
        [/^Invalid interval: (.*)$/, "无效的轮询间隔：$1"],
        [/^Invalid menu location: (.*) \(choices: (.*)\)$/, "无效的菜单位置：$1（可选值：$2）"],
        [/^Failed to read config file (.*)$/, "读取配置文件失败：$1"],
        [/^Invalid config file: (.*)$/, "配置文件格式无效：$1"],
        [/^Unknown action: (.*)$/, "未知操作：$1"],
        [/^Rule monitor is already running \(pid (\d+)\)$/, "规则监控已在运行（pid $1）"],
        [/^Unable to determine executable path: (.*)$/, "无法确定当前程序路径：$1"],
        [/^Failed to write pid file: (.*)$/, "写入 pid 文件失败：$1"],
        [/^Failed to read executable (.*)$/, "读取程序失败：$1"],
        [/^Failed to set permissions: (.*)$/, "设置权限失败：$1"],
        [/^iptables (.*) failed: (.*)$/, "iptables $1 失败：$2"],
        [/^Failed to run insmod: (.*)$/, "执行 insmod 失败：$1"],
        [/^Failed to load xt_ASUS_FULLCONE_NAT1\.ko: (.*)$/, "加载 xt_ASUS_FULLCONE_NAT1.ko 失败：$1"],
        [/^Kernel release mismatch \(module (.*), running (.*)\)$/, "内核版本不匹配（模块 $1，当前 $2）"],
        [/^Primary WAN is not ready, or the current default egress (.*) is not part of the WAN configuration \(candidates: (.*)\)$/, "主 WAN 尚未就绪，或当前默认出口 $1 不属于 WAN 配置（候选：$2）"],
        [/^Upstream NAT probe failed \(no response from (\d+) STUN servers\)$/, "上游 NAT 探测失败（$1 个 STUN 服务器无响应）"],
        [/^Upstream cone NAT \((\d+) samples all mapped to (.*); NAT1\/2\/3 not distinguished\)$/, "上游为锥形 NAT（$1 个样本映射均为 $2；未细分 NAT1/2/3）"],
        [/^Upstream symmetric NAT \(NAT4, mappings changed across (\d+) samples\)$/, "上游出口为对称型 NAT（NAT4，$1 个样本映射随目标变化）"]
    ];
    for (var i = 0; i < rules.length; i++) {
        if (rules[i][0].test(s)) return s.replace(rules[i][0], rules[i][1]);
    }
    var suffix = ". Refusing to insmod an incompatible kernel module to avoid a crash; rebuild against the GPL source matching the running firmware and regenerate xt_ASUS_FULLCONE_NAT1.abi.";
    var pos = s.indexOf(suffix);
    if (pos >= 0) {
        return fcTrBackendMessage(s.substring(0, pos)) + "。为避免加载不兼容的内核模块导致崩溃，已拒绝 insmod；请使用与当前固件匹配的 GPL 源码重新编译并生成 xt_ASUS_FULLCONE_NAT1.abi。";
    }
    s = s.replace(" · ASUS_FULLCONE_NAT1 kernel acceleration", " · ASUS_FULLCONE_NAT1 内核加速");
    s = s.replace(" · missing ASUS_FULLCONE_NAT1 acceleration component", " · 缺少 ASUS_FULLCONE_NAT1 加速组件");
    s = s.replace(/ \(private IPv4\)$/, "（私网 IPv4）");
    s = s.replace(/ \(public IPv4\)$/, "（公网 IPv4）");
    return s;
}

function fcTrBackendError(msg) {
    if (!msg) return "";
    if (!fcEN) return fcTrBackendMessage(msg);
    if (!/[一-鿿]/.test(msg)) return msg;
    var map = [
        ["无效的设备地址：", "Invalid device address: "],
        ["无效的生效范围：", "Invalid scope mode: "],
        ["无效的 LAN 子网：", "Invalid LAN subnet: "],
        ["无效的菜单项：", "Invalid menu location: "],
        ["无效的菜单位置：", "Invalid menu location: "],
        ["无效的轮询间隔：", "Invalid interval: "]
    ];
    for (var i = 0; i < map.length; i++) {
        if (msg.indexOf(map[i][0]) === 0) return map[i][1] + msg.substring(map[i][0].length);
    }
    if (msg.indexOf("设备数量过多") === 0) return "Too many devices (max 256)";
    if (msg.indexOf("轮询间隔必须在") === 0) return "Interval must be between 2 and 3600 seconds";
    if (msg.indexOf("当前未开启全锥形 NAT") === 0) return "Full Cone NAT is not enabled";
    if (msg.indexOf("检测到其他 Full Cone") === 0) return "Conflicting Full Cone / accelerator rules detected";
    if (msg.indexOf("当前固件缺少 ASUS_FULLCONE_NAT1") === 0) return "ASUS_FULLCONE_NAT1 kernel component is missing";
    return msg;
}

var FC_LANG_LABELS = {
    EN: "English",
    TW: "繁體中文",
    CN: "简体中文",
    JP: "日本語",
    KR: "한국어",
    CZ: "Čeština",
    PL: "Polski",
    RU: "Русский",
    DE: "Deutsch",
    FR: "Français",
    TR: "Türkçe",
    TH: "ไทย",
    MS: "Bahasa Melayu",
    NO: "Norsk",
    FI: "Suomi",
    DA: "Dansk",
    SV: "Svenska",
    BR: "Português (Brasil)",
    ES: "Español",
    IT: "Italiano",
    UK: "Українська",
    HU: "Magyar",
    RO: "Română",
    NL: "Nederlands",
    SL: "Slovenščina"
};

function fcApplyStaticLang() {
    document.title = fcT("华硕路由器 Full Cone（NAT1）插件", "ASUS Router Full Cone (NAT1) Plugin");
    if (!fcEN) return;
    var nodes = document.querySelectorAll("[data-en]");
    for (var i = 0; i < nodes.length; i++) {
        if (nodes[i].tagName === "INPUT") {
            nodes[i].value = nodes[i].getAttribute("data-en");
        } else {
            nodes[i].textContent = nodes[i].getAttribute("data-en");
        }
    }
}

function fcFixLanguageLabels() {
    var nodes = document.querySelectorAll("#TopBanner .navigation dd a");
    for (var i = 0; i < nodes.length; i++) {
        var key = String(nodes[i].id || "").toUpperCase();
        var text = String(nodes[i].textContent || "").trim();
        if (FC_LANG_LABELS[key] && (!text || /^\?+$/.test(text))) {
            nodes[i].textContent = FC_LANG_LABELS[key];
        }
    }
    var selected = document.getElementById("selected_lang");
    if (selected) {
        var current = String(selected.textContent || "").trim();
        var langKey = String(fcPreferredLang || "").trim().toUpperCase();
        if (FC_LANG_LABELS[langKey] && (!current || /^\?+$/.test(current))) {
            selected.textContent = FC_LANG_LABELS[langKey];
        }
    }
}

function fcParseTokens(value) {
    var out = [];
    var parts = String(value || "").split(/[\s,]+/);
    for (var i = 0; i < parts.length; i++) {
        var v = parts[i].trim().toLowerCase();
        if (v && out.indexOf(v) < 0) out.push(v);
    }
    return out;
}

function fcFillForm(d) {
    fcById("enabled").value = d.enabled ? "1" : "0";
    if (d.scope) {
        fcById("scope_mode").value = d.scope.mode || "all";
        fcById("scope_devices").value = (d.scope.devices || []).join(",");
    }
    fcById("reconcile_interval").value = (d.config && d.config.reconcile_interval_secs) ? d.config.reconcile_interval_secs : 5;
    fcById("stun_servers").value = (d.stun_servers || []).join(", ");
    fcById("extra_cidrs").value = (d.extra_cidrs || []).join(",");
    fcUpdateScopeUI();
    fcSyncClientChecks();
    fcSyncExtraChecks();
}

function fcUpdateScopeUI() {
    var mode = fcById("scope_mode").value;
    var disabled = mode === "all";
    fcById("scope_devices").disabled = disabled;
    var note = disabled
        ? fcT("all 模式下列表不生效；选择 whitelist / blacklist 后可勾选下方设备。",
            "The list is ignored in all mode; pick whitelist / blacklist and select devices below.")
        : fcT("仅 whitelist / blacklist 模式生效；MAC 会按租约和 ARP 解析当前 IP。",
            "Used in whitelist / blacklist mode; MAC is resolved to the current IP via leases and ARP.");
    fcById("scope_note").textContent = note;
}

function fcSyncClientChecks() {
    var tokens = fcParseTokens(fcById("scope_devices").value);
    var boxes = document.querySelectorAll("input.client-pick");
    for (var i = 0; i < boxes.length; i++) {
        var ip = (boxes[i].getAttribute("data-ip") || "").toLowerCase();
        var mac = (boxes[i].getAttribute("data-mac") || "").toLowerCase();
        boxes[i].checked = (ip && tokens.indexOf(ip) >= 0) || (mac && tokens.indexOf(mac) >= 0);
    }
}

function fcToggleClient(box) {
    var ip = (box.getAttribute("data-ip") || "").toLowerCase();
    var mac = (box.getAttribute("data-mac") || "").toLowerCase();
    var token = mac || ip;
    var tokens = fcParseTokens(fcById("scope_devices").value);
    var idx;
    if (box.checked) {
        if (token && tokens.indexOf(token) < 0) tokens.push(token);
        if (ip && mac && tokens.indexOf(ip) >= 0) tokens.splice(tokens.indexOf(ip), 1);
    } else {
        for (idx = tokens.length - 1; idx >= 0; idx--) {
            if (tokens[idx] === ip || tokens[idx] === mac) tokens.splice(idx, 1);
        }
    }
    fcById("scope_devices").value = tokens.join(",");
    fcFormDirty = true;
    fcSyncClientChecks();
}

function fcSyncExtraChecks() {
    var tokens = fcParseTokens(fcById("extra_cidrs").value);
    var boxes = document.querySelectorAll("input.extra-pick");
    for (var i = 0; i < boxes.length; i++) {
        var cidr = (boxes[i].getAttribute("data-cidr") || "").toLowerCase();
        boxes[i].checked = tokens.indexOf(cidr) >= 0;
    }
}

function fcToggleExtraLan(box) {
    var cidr = (box.getAttribute("data-cidr") || "").toLowerCase();
    var tokens = fcParseTokens(fcById("extra_cidrs").value);
    var idx = tokens.indexOf(cidr);
    if (box.checked) {
        if (idx < 0) tokens.push(cidr);
    } else if (idx >= 0) {
        tokens.splice(idx, 1);
    }
    fcById("extra_cidrs").value = tokens.join(",");
    fcFormDirty = true;
    fcSyncExtraChecks();
}

function fcRenderExtraCandidates(d) {
    var list = d.extra_lan_candidates || [];
    var el = fcById("extra_lan_list");
    if (!list.length) {
        el.textContent = fcT("未检测到其他 LAN 桥接网段。", "No extra bridged LAN subnets detected.");
        return;
    }
    var html = fcT("检测到的可选 LAN 子网：", "Detected optional LAN subnets: ");
    for (var i = 0; i < list.length; i++) {
        var c = list[i];
        html += '<label style="margin-right:10px;"><input type="checkbox" class="extra-pick" data-cidr="' +
            fcEsc(c.cidr || "") + '" onchange="fcToggleExtraLan(this)" /> ' +
            fcEsc((c.iface || "") + " " + (c.cidr || "")) + '</label>';
    }
    el.innerHTML = html;
    fcSyncExtraChecks();
}

function fcRenderAction(d) {
    var el = fcById("action_result");
    var last = d.last_action;
    if (!last) {
        el.textContent = "-";
        el.style.color = "";
        return;
    }
    var label = fcActionLabel(last.action);
    if (last.pending) {
        el.textContent = label + " · " + fcT("执行中…", "Running…") + " · " + fcFmtTime(last.time);
        el.style.color = "#ffcc80";
        return;
    }
    var ok = !!last.ok;
    var rawMsg = fcEN ? (last.message_en || last.message || "") : (last.message || "");
    var msg = fcEN ? rawMsg : fcTrBackendMessage(rawMsg);
    el.textContent = label + " · " + (ok ? fcT("成功", "OK") : fcT("失败", "Failed")) +
        (msg ? " · " + msg : "") + " · " + fcFmtTime(last.time);
    el.style.color = ok ? "#8be9a8" : "#ff8a80";
}

function fcRenderHistory(d) {
    var list = d.recent_actions || [];
    var html = "";
    for (var i = 0; i < list.length; i++) {
        var a = list[i];
        var ok = !!a.ok;
        var rawMsg = fcEN ? (a.message_en || a.message || "") : (a.message || "");
        var msg = fcEN ? rawMsg : fcTrBackendMessage(rawMsg);
        html += "<tr>" +
            "<td>" + fcEsc(fcFmtTime(a.time)) + "</td>" +
            "<td>" + fcEsc(fcActionLabel(a.action)) + "</td>" +
            "<td style=\"color:" + (ok ? "#8be9a8" : "#ff8a80") + "\">" +
            (ok ? fcT("成功", "OK") : fcT("失败", "Failed")) + "</td>" +
            "<td>" + fcEsc(msg) + "</td>" +
        "</tr>";
    }
    fcById("history_body").innerHTML = html || '<tr><td colspan="4">' + fcT("暂无记录", "No history") + '</td></tr>';
}

function fcRenderRules(d) {
    var rules = (d.traffic && d.traffic.rules) ? d.traffic.rules : [];
    var html = "";
    for (var i = 0; i < rules.length; i++) {
        var r = rules[i];
        html += "<tr>" +
            "<td>" + fcEsc(r.target || "-") + "</td>" +
            "<td>" + fcEsc(r.source || "-") + "</td>" +
            "<td>" + fcEsc(r.pkts || 0) + "</td>" +
            "<td>" + fcEsc(fcFmtBytes(r.bytes || 0)) + "</td>" +
        "</tr>";
    }
    fcById("rules_body").innerHTML = html || '<tr><td colspan="4">' + fcT("暂无规则", "No rules") + '</td></tr>';
}

function fcRenderStatus(d) {
    var active = !!d.active;
    var enabled = !!d.enabled;
    var badge = active ? fcT("已开启", "Active") : (enabled ? fcT("已启用但规则未生效", "Enabled but not active") : fcT("已停用", "Disabled"));
    fcById("current_state").textContent = badge;

    var errs = [];
    if (d.conflict) errs.push(fcT("检测到其他 Full Cone / 加速规则，可能冲突，请先停用其他插件。", "Another Full Cone / accelerator rule was detected; disable the other plugin first."));
    if (d.rule_error) {
        var ruleErr = fcEN ? (d.rule_error_en || d.rule_error) : fcTrBackendMessage(d.rule_error);
        errs.push(fcT("规则错误：", "Rule error: ") + ruleErr);
    }
    if (d.wan && d.wan.error && enabled) errs.push(fcT("WAN 不可用：", "WAN unavailable: ") + fcTrBackendError(d.wan.error));
    fcById("runtime_err").innerHTML = errs.length ? fcEsc(errs.join(" ")) : "-";
    fcById("runtime_err").style.color = errs.length ? "#ff8a80" : "";

    fcRenderAction(d);

    var dev = d.device || {};
    var platform = dev.platform || "-";
    if (!fcEN) platform = fcTrBackendMessage(platform);
    fcById("device_info").textContent = (dev.model || "-") + " · " + (dev.fw_type || "-") + " · " + (dev.firmware || "-") +
        " · " + platform;

    var module = d.module || {};
    var moduleReason = fcEN ? (module.reason_en || module.reason || "-") : fcTrBackendMessage(module.reason || "-");
    if (module.module_present) {
        fcById("module_info").textContent = (module.ok ? "✓ " : "✗ ") + moduleReason +
            (module.loaded ? fcT(" · 已加载", " · loaded") : fcT(" · 未加载", " · not loaded"));
        fcById("module_info").style.color = module.ok ? "" : "#ff8a80";
    } else {
        fcById("module_info").textContent = moduleReason || fcT("使用固件内建 target", "Using firmware built-in target");
        fcById("module_info").style.color = "";
    }

    var wanDesc = (d.wan && d.wan.description) ? d.wan.description : fcT("未就绪", "Not ready");
    if (!fcEN) wanDesc = fcTrBackendMessage(wanDesc);
    fcById("wan_info").textContent = wanDesc;
    var wan = d.wan || {};
    if (wan.ipv6_addr) {
        fcById("wan_ipv6").textContent = wan.ipv6_addr + "/" + (wan.ipv6_prefix || 64);
    } else {
        fcById("wan_ipv6").textContent = "-";
    }

    var up = d.upstream_nat || {};
    if (up.checked) {
        var extra = [];
        if (up.mapped_ip) extra.push(up.mapped_ip + ":" + (up.mapped_port || 0));
        if (up.samples) extra.push(fcT("样本 ", "samples ") + up.samples);
        var upSummary = fcEN ? (up.summary_en || up.summary || "") : fcTrBackendMessage(up.summary || "");
        fcById("upstream_info").textContent = (up.code || "--") + " · " + upSummary +
            (extra.length ? " · " + extra.join(" · ") : "");
    } else {
        fcById("upstream_info").textContent = fcT("等待探测", "Not checked yet");
    }

    var tr = d.traffic || {};
    var trafficText = tr.available ?
        (fcT("出站 ", "TX ") + (tr.tx_pkts || 0) + fcT(" 包 / ", " pkts / ") + fcFmtBytes(tr.tx_bytes)) : fcT("暂无统计", "No statistics");
    fcById("traffic_info").textContent = trafficText;
    fcRenderRules(d);

    var sc = d.scope || {};
    var cidrs = (sc.cidrs && sc.cidrs.length) ? (" · " + fcT("子网 ", "subnets ") + sc.cidrs.join(", ")) : "";
    fcById("scope_info").textContent = fcT("模式：", "Mode: ") + (sc.mode || "-") +
        fcT(" · 已解析 ", " · resolved ") + (sc.resolved_count || 0) + fcT(" 个 IP · 在线 ", " IPs · online ") + (sc.online_count || 0) + fcT(" 台", "") + cidrs;

    var svc = d.service || {};
    var hbAge = null;
    if (svc.heartbeat) {
        hbAge = Math.max(0, Math.floor(Date.now() / 1000) - Number(svc.heartbeat));
    }
    if (svc.monitor_running) {
        if (hbAge !== null && hbAge > 30) {
            fcById("monitor_info").textContent = fcT("守护无响应（最后心跳 ", "Monitor not responding (last heartbeat ") + hbAge + fcT(" 秒前）", "s ago)");
            fcById("monitor_info").style.color = "#ff8a80";
        } else {
            var hb = hbAge !== null ? fcT("，心跳 ", ", heartbeat ") + hbAge + fcT(" 秒前", "s ago") : "";
            var cron = svc.watchdog_cron ? fcT("，看门狗已启用", ", watchdog on") : fcT("，看门狗未启用", ", watchdog off");
            fcById("monitor_info").textContent = fcT("运行中 (pid ", "Running (pid ") + svc.pid + ")" + hb + cron;
            fcById("monitor_info").style.color = "";
        }
    } else {
        fcById("monitor_info").textContent = fcT("未运行", "Not running");
        fcById("monitor_info").style.color = "#ff8a80";
    }

    var clients = d.clients || [];
    var html = "";
    for (var i = 0; i < clients.length; i++) {
        var c = clients[i];
        html += "<tr>" +
            '<td><input type="checkbox" class="client-pick" data-ip="' + fcEsc(c.ip || "") + '" data-mac="' + fcEsc(c.mac || "") + '" onchange="fcToggleClient(this)" /></td>' +
            "<td>" + fcEsc(c.name || "-") + "</td>" +
            "<td>" + fcEsc(c.ip || "-") + "</td>" +
            "<td>" + fcEsc(c.mac || "-") + "</td>" +
            "<td>" + (c.online ? fcT("在线", "Online") : fcT("租约", "Lease")) + "</td>" +
        "</tr>";
    }
    fcById("client_body").innerHTML = html || '<tr><td colspan="5">' + fcT("暂无客户端", "No clients") + '</td></tr>';
    fcSyncClientChecks();

    fcRenderExtraCandidates(d);
    fcRenderHistory(d);
}

function fcSchedulePoll(ms) {
    if (fcPollTimer) clearTimeout(fcPollTimer);
    fcPollTimer = setTimeout(function () {
        if (!document.hidden) {
            fcLoadStatus(false);
        } else {
            fcSchedulePoll(ms);
        }
    }, ms);
}

function fcLoadStatus(populate) {
    var url = "/user/asus_fullcone_nat1_status.json?ts=" + (new Date().getTime());
    if (window.fetch) {
        fetch(url, {cache: "no-store", credentials: "same-origin"}).then(function (r) {
            if (!r.ok) throw new Error("HTTP " + r.status);
            return r.json();
        }).then(function (d) {
            fcFullconeState = d;
            fcRenderStatus(d);
            if (!fcFormDirty) fcFillForm(d);
            fcSchedulePoll(d.last_action && d.last_action.pending ? 2000 : 8000);
        }).catch(function (e) {
            fcById("runtime_err").textContent = fcT("读取状态失败：", "Failed to read status: ") + e.message;
            fcSchedulePoll(8000);
        });
    } else {
        var xhr = new XMLHttpRequest();
        xhr.open("GET", url, true);
        xhr.onreadystatechange = function () {
            if (xhr.readyState === 4) {
                if (xhr.status === 200) {
                    try {
                        fcFullconeState = JSON.parse(xhr.responseText);
                        fcRenderStatus(fcFullconeState);
                        if (!fcFormDirty) fcFillForm(fcFullconeState);
                        fcSchedulePoll(fcFullconeState.last_action && fcFullconeState.last_action.pending ? 2000 : 8000);
                    } catch (e) {
                        fcById("runtime_err").textContent = fcT("解析状态失败", "Failed to parse status");
                        fcSchedulePoll(8000);
                    }
                } else {
                    fcSchedulePoll(8000);
                }
            }
        };
        xhr.send(null);
    }
}

function fcSetButtonsDisabled(disabled) {
    var buttons = document.querySelectorAll("input.button_gen, input[type=button]");
    for (var i = 0; i < buttons.length; i++) {
        buttons[i].disabled = disabled;
    }
}

function fcApplyAction(action) {
    if (fcSubmitting) return;
    if (action === "save" && fcById("scope_mode").value !== "all" && !fcById("scope_devices").value.trim()) {
        if (!confirm(fcT("当前模式需要填写设备 IP 或 MAC。仍要继续吗？", "This scope mode requires device IP or MAC entries. Continue anyway?"))) return;
    }
    fcSubmitting = true;
    fcSetButtonsDisabled(true);
    customSettings = customSettings || {};
    customSettings.asus_fullcone_nat1_action = action;
    if (action === "save") {
        customSettings.asus_fullcone_nat1_enabled = fcById("enabled").value;
        customSettings.asus_fullcone_nat1_scope_mode = fcById("scope_mode").value;
        customSettings.asus_fullcone_nat1_scope_devices = fcById("scope_devices").value.trim().replace(/[\s,]+/g, ",");
        customSettings.asus_fullcone_nat1_extra_cidrs = fcById("extra_cidrs").value.trim().replace(/[\s,]+/g, ",");
        customSettings.asus_fullcone_nat1_reconcile_interval = fcById("reconcile_interval").value.trim();
        customSettings.asus_fullcone_nat1_stun_servers = fcById("stun_servers").value.trim().replace(/[\s,]+/g, ",");
    }
    fcById("action_script").value = "restart_asus_fullcone_nat1";
    fcById("amng_custom").value = JSON.stringify(customSettings);
    if (typeof showLoading === "function") showLoading();
    document.forms["form"].submit();
}

function fcRefreshStatus() {
    fcLoadStatus(false);
}

function fcResetFormDefaults() {
    fcById("enabled").value = "0";
    fcById("scope_mode").value = "all";
    fcById("scope_devices").value = "";
    fcById("extra_cidrs").value = "";
    fcById("reconcile_interval").value = "5";
    fcById("stun_servers").value = FC_DEFAULT_STUN;
    fcFormDirty = true;
    fcUpdateScopeUI();
    fcSyncClientChecks();
    fcSyncExtraChecks();
}

function fcExportConfig() {
    var cfg = {
        enabled: fcById("enabled").value === "1",
        scope: {
            mode: fcById("scope_mode").value,
            devices: fcParseTokens(fcById("scope_devices").value)
        },
        extra_cidrs: fcParseTokens(fcById("extra_cidrs").value),
        stun_servers: fcParseTokens(fcById("stun_servers").value),
        reconcile_interval_secs: Number(fcById("reconcile_interval").value) || 5
    };
    if (fcFullconeState && fcFullconeState.config) {
        cfg.menu_location = fcFullconeState.config.menu_location;
    }
    var blob = new Blob([JSON.stringify(cfg, null, 2)], {type: "application/json"});
    var url = URL.createObjectURL(blob);
    var a = document.createElement("a");
    a.href = url;
    a.download = "asus-fullcone-nat1-config.json";
    document.body.appendChild(a);
    a.click();
    setTimeout(function () { document.body.removeChild(a); URL.revokeObjectURL(url); }, 0);
}

function fcImportConfigFile(input) {
    if (!input.files || !input.files.length) return;
    var reader = new FileReader();
    reader.onload = function () {
        try {
            var cfg = JSON.parse(reader.result);
            if (typeof cfg !== "object" || cfg === null) throw new Error("invalid JSON object");
            fcById("enabled").value = cfg.enabled ? "1" : "0";
            if (cfg.scope && cfg.scope.mode) fcById("scope_mode").value = cfg.scope.mode;
            if (cfg.scope && cfg.scope.devices) fcById("scope_devices").value = [].concat(cfg.scope.devices).join(",");
            if (cfg.extra_cidrs) fcById("extra_cidrs").value = [].concat(cfg.extra_cidrs).join(",");
            if (cfg.stun_servers) fcById("stun_servers").value = [].concat(cfg.stun_servers).join(",");
            if (cfg.reconcile_interval_secs) fcById("reconcile_interval").value = cfg.reconcile_interval_secs;
            fcFormDirty = true;
            fcUpdateScopeUI();
            fcSyncClientChecks();
            fcSyncExtraChecks();
            fcById("runtime_err").textContent = fcT("配置已载入表单，请点击“保存并应用”使其生效。", "Config loaded into the form; click Save & apply to activate it.");
            fcById("runtime_err").style.color = "#ffcc80";
        } catch (e) {
            fcById("runtime_err").textContent = fcT("导入配置失败：", "Failed to import config: ") + e.message;
            fcById("runtime_err").style.color = "#ff8a80";
        }
    };
    reader.readAsText(input.files[0]);
    input.value = "";
}

function initial() {
    fcApplyStaticLang();
    var form = document.forms["form"];
    form.elements["current_page"].value = window.location.pathname.substring(1);
    form.elements["next_page"].value = form.elements["current_page"].value;
    if (typeof show_menu === "function") show_menu();
    fcFixLanguageLabels();
    fcById("enabled").value = "0";
    fcById("scope_mode").value = "all";
    fcById("scope_devices").value = "";
    fcById("extra_cidrs").value = "";
    fcById("reconcile_interval").value = "5";
    fcById("stun_servers").value = FC_DEFAULT_STUN;
    fcUpdateScopeUI();
    fcLoadStatus(true);
    fcById("enabled").onchange = function () { fcFormDirty = true; };
    fcById("scope_mode").onchange = function () { fcFormDirty = true; fcUpdateScopeUI(); };
    fcById("scope_devices").oninput = function () { fcFormDirty = true; fcSyncClientChecks(); };
    fcById("extra_cidrs").oninput = function () { fcFormDirty = true; fcSyncExtraChecks(); };
    fcById("reconcile_interval").oninput = function () { fcFormDirty = true; };
    fcById("stun_servers").oninput = function () { fcFormDirty = true; };
}
</script>
</head>
<body onload="initial();" class="bg">
<div id="TopBanner"></div>
<div id="Loading" class="popup_bg"></div>
<iframe name="hidden_frame" id="hidden_frame" src="" width="0" height="0" frameborder="0"></iframe>
<form method="post" name="form" action="start_apply.htm" target="hidden_frame">
<input type="hidden" name="current_page" value="" />
<input type="hidden" name="next_page" value="" />
<input type="hidden" name="group_id" value="" />
<input type="hidden" name="modified" value="0" />
<input type="hidden" name="action_mode" value="apply" />
<input type="hidden" name="action_wait" value="3" />
<input type="hidden" name="first_time" value="" />
<input type="hidden" name="action_script" id="action_script" value="restart_asus_fullcone_nat1" />
<input type="hidden" name="preferred_lang" value="<% nvram_get("preferred_lang"); %>" />
<input type="hidden" name="firmver" value="<% nvram_get("firmver"); %>" />
<input type="hidden" name="amng_custom" id="amng_custom" value="" />
<table class="content" align="center" cellpadding="0" cellspacing="0">
<tr>
<td width="17">&nbsp;</td>
<td valign="top" width="202"><div id="mainMenu"></div><div id="subMenu"></div></td>
<td valign="top">
<div id="tabMenu" class="submenuBlock"></div>
<table width="98%" border="0" align="left" cellpadding="0" cellspacing="0">
<tr><td align="left" valign="top">
<table width="760px" border="0" cellpadding="5" cellspacing="0" bordercolor="#6b8fa3" class="FormTitle">
<tr><td bgcolor="#4D595D" colspan="3" valign="top">
<div>&nbsp;</div>
<div class="formfonttitle" data-en="ASUS Router Full Cone (NAT1) Plugin">华硕路由器 Full Cone（NAT1）插件</div>
<div style="margin:10px 0 10px 5px;" class="splitLine"></div>
<table width="100%" border="1" align="center" cellpadding="4" cellspacing="0" bordercolor="#6b8fa3" class="FormTable">
<tr><th width="35%" data-en="Current status">当前状态</th><td id="current_state" data-en="Loading">读取中</td></tr>
<tr><th data-en="Rule alerts">规则提示</th><td id="runtime_err">-</td></tr>
<tr><th data-en="Last action">最近操作</th><td id="action_result">-</td></tr>
<tr><th data-en="Device info">设备信息</th><td id="device_info">-</td></tr>
<tr><th data-en="Module ABI">模块校验</th><td id="module_info">-</td></tr>
<tr><th data-en="WAN egress">WAN 出口</th><td id="wan_info">-</td></tr>
<tr><th data-en="WAN IPv6">WAN IPv6</th><td id="wan_ipv6">-</td></tr>
<tr><th data-en="Upstream NAT">上游 NAT</th><td id="upstream_info">-</td></tr>
<tr><th data-en="Counters">命中统计</th><td id="traffic_info">-</td></tr>
<tr><th data-en="Scope resolution">范围解析</th><td id="scope_info">-</td></tr>
<tr><th data-en="Rule monitor">规则守护</th><td id="monitor_info">-</td></tr>
<tr>
  <th data-en="Enable Full Cone NAT">启用全锥形 NAT</th>
  <td>
    <select id="enabled" class="input_option">
      <option value="0" data-en="No">否</option>
      <option value="1" data-en="Yes">是</option>
    </select>
  </td>
</tr>
<tr>
  <th data-en="Scope">生效设备范围</th>
  <td>
    <select id="scope_mode" class="input_option">
      <option value="all" data-en="All main LAN devices">全部主 LAN 设备</option>
      <option value="whitelist" data-en="Selected devices only">仅指定设备</option>
      <option value="blacklist" data-en="Exclude selected devices">排除指定设备</option>
    </select>
  </td>
</tr>
<tr>
  <th data-en="Device IP / MAC list">设备 IP / MAC 列表</th>
  <td>
    <input type="text" id="scope_devices" class="input_32_table" style="width:95%" placeholder="192.168.50.10,aa:bb:cc:dd:ee:ff" />
    <div id="scope_note" style="font-size:12px;color:#98a2b3;margin-top:4px;"></div>
  </td>
</tr>
<tr>
  <th data-en="Extra LAN subnets">额外 LAN 子网</th>
  <td>
    <input type="text" id="extra_cidrs" class="input_32_table" style="width:95%" placeholder="192.168.2.0/24" />
    <div style="font-size:12px;color:#98a2b3;margin-top:4px;" data-en="Optional extra private IPv4 subnets (comma separated, up to 8). Main LAN is always included.">可选的额外私有 IPv4 网段（逗号分隔，最多 8 个）；主 LAN 始终包含。</div>
    <div id="extra_lan_list" style="font-size:12px;color:#98a2b3;margin-top:4px;"></div>
  </td>
</tr>
<tr>
  <th data-en="Monitor interval (s)">守护轮询间隔（秒）</th>
  <td><input type="number" id="reconcile_interval" min="2" max="3600" class="input_option" style="width:90px;" value="5" /></td>
</tr>
<tr>
  <th data-en="STUN servers">STUN 服务器</th>
  <td>
    <input type="text" id="stun_servers" class="input_32_table" style="width:95%" />
    <div style="font-size:12px;color:#98a2b3;margin-top:4px;" data-en="Comma separated host:port list, up to 8.">逗号分隔的 host:port 列表，最多 8 个。</div>
  </td>
</tr>
</table>
<div style="font-size:12px;color:#ffcc80;margin:8px 0;">
  <span data-en="Full Cone NAT exposes in-scope UDP mappings to arbitrary sources; the router itself is excluded.">全锥形 NAT 会暴露范围内设备的 UDP 映射；路由器自身始终被排除。</span>
</div>
<div class="apply_gen">
<input type="button" class="button_gen" onclick="fcApplyAction('save');" value="保存并应用" data-en="Save &amp; apply" />
<input type="button" class="button_gen" onclick="fcApplyAction('reapply');" value="重新应用规则" data-en="Reapply rules" />
<input type="button" class="button_gen" onclick="fcApplyAction('recover');" value="清理残留规则" data-en="Clean residual rules" />
<input type="button" class="button_gen" onclick="fcApplyAction('stun');" value="重测上游 NAT" data-en="Retest upstream NAT" />
<input type="button" class="button_gen" onclick="fcRefreshStatus();" value="刷新状态" data-en="Refresh status" />
<input type="button" class="button_gen" onclick="fcResetFormDefaults();" value="重置表单" data-en="Reset form" />
<input type="button" class="button_gen" onclick="fcExportConfig();" value="导出配置" data-en="Export config" />
</div>
<div style="margin:8px 0;">
  <input type="file" id="import_file" accept=".json,application/json" onchange="fcImportConfigFile(this)" />
  <span style="font-size:12px;color:#98a2b3;" data-en="Import into form, then Save &amp; apply">导入到表单后点击“保存并应用”</span>
</div>
<div style="margin:10px 0 10px 5px;" class="splitLine"></div>
<table width="100%" border="1" align="center" cellpadding="4" cellspacing="0" bordercolor="#6b8fa3" class="FormTable">
<thead><tr>
  <th data-en="Rule target">规则目标</th>
  <th data-en="Source">来源</th>
  <th data-en="Packets">包数</th>
  <th data-en="Bytes">字节</th>
</tr></thead>
<tbody id="rules_body"><tr><td colspan="4" data-en="Loading">读取中</td></tr></tbody>
</table>
<div style="margin:10px 0 10px 5px;" class="splitLine"></div>
<table width="100%" border="1" align="center" cellpadding="4" cellspacing="0" bordercolor="#6b8fa3" class="FormTable">
<thead><tr>
  <th width="48" data-en="Pick">选择</th>
  <th data-en="Name">名称</th>
  <th data-en="IP">IP</th>
  <th data-en="MAC">MAC</th>
  <th data-en="State">状态</th>
</tr></thead>
<tbody id="client_body"><tr><td colspan="5" data-en="Loading">读取中</td></tr></tbody>
</table>
<div style="margin:10px 0 10px 5px;" class="splitLine"></div>
<table width="100%" border="1" align="center" cellpadding="4" cellspacing="0" bordercolor="#6b8fa3" class="FormTable">
<thead><tr>
  <th data-en="Time">时间</th>
  <th data-en="Action">操作</th>
  <th data-en="Result">结果</th>
  <th data-en="Message">信息</th>
</tr></thead>
<tbody id="history_body"><tr><td colspan="4" data-en="Loading">读取中</td></tr></tbody>
</table>
</td></tr>
</table>
</td></tr>
</table>
</td>
<td width="10" align="center" valign="top"></td>
</tr>
</table>
</form>
<div id="footer"></div>
</body>
</html>
