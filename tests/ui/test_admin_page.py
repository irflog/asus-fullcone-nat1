#!/usr/bin/env python3
import http.server
import json
import os
import pathlib
import tempfile
import threading
import time
import urllib.parse

from playwright.sync_api import sync_playwright

ROOT = pathlib.Path(__file__).resolve().parents[2]


def build_status():
    now = int(time.time())
    return {
        "ok": True,
        "active": True,
        "enabled": True,
        "pending": False,
        "residual": False,
        "conflict": False,
        "rule_error": "",
        "rule_error_en": "",
        "device": {
            "model": "RT-BE86U",
            "fw_type": "Asuswrt-Merlin",
            "firmware": "3.0.0.6.102.9_0",
            "platform": "4.19.294 (aarch64) · ASUS_FULLCONE_NAT1 内核加速",
        },
        "module": {
            "module_present": True,
            "abi_present": True,
            "loaded": True,
            "target": True,
            "ok": True,
            "reason": "内核版本、配置与构建指纹匹配",
            "reason_en": "Kernel release, config and build fingerprint match",
        },
        "wan": {
            "ready": True,
            "description": "ppp0 100.64.0.2（私网 IPv4）",
            "ipv6_addr": "2409:8a4c:1:2::1",
            "ipv6_prefix": 64,
            "error": "",
        },
        "upstream_nat": {
            "checked": True,
            "code": "NAT1-3",
            "summary": "上游为锥形 NAT",
            "summary_en": "Upstream cone NAT",
            "mapped_ip": "203.0.113.7",
            "mapped_port": 40000,
            "samples": 2,
        },
        "traffic": {
            "available": True,
            "tx_pkts": 10,
            "tx_bytes": 2048,
            "rules": [
                {
                    "target": "ASUS_FULLCONE_NAT1",
                    "source": "192.168.50.0/24",
                    "destination": "0.0.0.0/0",
                    "pkts": 10,
                    "bytes": 2048,
                }
            ],
        },
        "scope": {
            "mode": "whitelist",
            "devices": ["192.168.50.10"],
            "lan_cidr": "192.168.50.0/24",
            "cidrs": ["192.168.50.0/24"],
            "resolved_count": 1,
            "online_count": 1,
        },
        "extra_cidrs": [],
        "extra_lan_candidates": [
            {"iface": "br1", "cidr": "192.168.2.0/24", "ip": "192.168.2.1"}
        ],
        "service": {
            "monitor_running": True,
            "pid": 123,
            "heartbeat": now,
            "heartbeat_age": 0,
            "watchdog_cron": True,
        },
        "last_action": {
            "action": "save",
            "ok": True,
            "pending": False,
            "message": "保存并应用完成",
            "message_en": "Saved and applied",
            "time": now,
        },
        "recent_actions": [
            {
                "time": now,
                "action": "save",
                "ok": True,
                "message": "保存并应用完成",
                "message_en": "Saved and applied",
            }
        ],
        "clients": [
            {
                "name": "laptop",
                "ip": "192.168.50.10",
                "mac": "aa:bb:cc:dd:ee:01",
                "online": True,
            }
        ],
        "config": {"reconcile_interval_secs": 5, "menu_location": "wan"},
        "stun_servers": ["stun.cloudflare.com:3478", "stun.l.google.com:19302"],
    }


class Handler(http.server.BaseHTTPRequestHandler):
    root = None
    status_file = None

    def do_GET(self):
        parsed = urllib.parse.urlparse(self.path)
        path = parsed.path
        if path == "/user5.asp":
            data = (self.root / "page-cn.html").read_bytes()
            ctype = "text/html; charset=utf-8"
        elif path == "/user5-en.asp":
            data = (self.root / "page-en.html").read_bytes()
            ctype = "text/html; charset=utf-8"
        elif path == "/user/asus_fullcone_nat1_status.json":
            data = self.status_file.read_bytes()
            ctype = "application/json"
        elif path in ("/js/jquery.js", "/general.js", "/popup.js", "/help.js"):
            if path == "/popup.js":
                text = "function showLoading(){}; function hideLoading(){};"
            else:
                text = ""
            data = text.encode()
            ctype = "application/javascript"
        elif path == "/state.js":
            text = """
var firmwareRefreshCalls = 0;
function refreshStatus(xhr){ firmwareRefreshCalls++; }
function parseTokens(pf, ar){ return "firmware:" + pf; }
function show_menu(){
    document.getElementById("mainMenu").textContent = "menu";
    var banner = document.getElementById("TopBanner");
    if (banner) {
        banner.innerHTML = '<ul class="navigation"><li><dl><dt id="selected_lang">English</dt>' +
            '<dd><a id="CN" href="#">????</a></dd><dd><a id="TW" href="#">?</a></dd></dl></li></ul>';
    }
}
"""
            data = text.encode()
            ctype = "application/javascript"
        elif path in ("/index_style.css", "/form_style.css"):
            data = b""
            ctype = "text/css"
        else:
            self.send_error(404)
            return
        self.send_response(200)
        self.send_header("Content-Type", ctype)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def log_message(self, *args):
        pass


def main():
    tmp = pathlib.Path(tempfile.mkdtemp(prefix="asus-fullcone-nat1-ui-"))
    page_src = (ROOT / "router-ui" / "asus-fullcone-nat1.asp").read_text()
    custom = json.dumps(
        {
            "asus_fullcone_nat1_action": "save",
            "asus_fullcone_nat1_enabled": "1",
            "asus_fullcone_nat1_scope_mode": "whitelist",
            "asus_fullcone_nat1_scope_devices": "192.168.50.10",
        },
        separators=(",", ":"),
    )
    for name, lang in (("page-cn.html", "CN"), ("page-en.html", "EN")):
        html = (
            page_src.replace("<% get_custom_settings(); %>", custom)
            .replace('<% nvram_get("preferred_lang"); %>', lang)
            .replace('<% nvram_get("firmver"); %>', "3.0.0.6.102.9_0")
        )
        (tmp / name).write_text(html)
    status_file = tmp / "status.json"
    status_file.write_text(json.dumps(build_status()))

    Handler.root = tmp
    Handler.status_file = status_file
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    port = server.server_address[1]
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()

    executable = os.environ.get("PLAYWRIGHT_CHROMIUM_EXECUTABLE")
    with sync_playwright() as p:
        launch_kwargs = {}
        if executable:
            launch_kwargs["executable_path"] = executable
        browser = p.chromium.launch(**launch_kwargs)
        page = browser.new_page(viewport={"width": 1400, "height": 1200})
        errors = []
        page.on("pageerror", lambda e: errors.append(str(e)))
        page.goto(f"http://127.0.0.1:{port}/user5.asp", wait_until="load")
        page.wait_for_function(
            "document.getElementById('current_state').textContent !== '读取中'"
        )
        assert not errors, errors
        assert "已开启" in page.locator("#current_state").inner_text()
        assert page.title() == "华硕路由器 Full Cone（NAT1）插件"
        assert page.locator(".formfonttitle").inner_text() == "华硕路由器 Full Cone（NAT1）插件"
        assert page.locator("#TopBanner .navigation dd a#CN").inner_text() == "简体中文"
        assert page.locator("#TopBanner .navigation dd a#TW").inner_text() == "繁體中文"
        assert page.evaluate(
            "(() => { refreshStatus(); return [window.firmwareRefreshCalls, parseTokens('x', [])]; })()"
        ) == [1, "firmware:x"]
        assert page.locator("#reconcile_interval").input_value() == "5"
        assert "stun.cloudflare.com" in page.locator("#stun_servers").input_value()
        assert page.locator("#rules_body tr").count() == 1
        assert page.locator("#history_body tr").count() == 1

        box = page.locator("input.client-pick").first
        assert box.is_checked()
        box.uncheck()
        assert page.locator("#scope_devices").input_value() == ""
        box.check()
        assert page.locator("#scope_devices").input_value() == "aa:bb:cc:dd:ee:01"

        page.locator("input.extra-pick").first.check()
        assert page.locator("#extra_cidrs").input_value() == "192.168.2.0/24"

        page.evaluate(
            "document.forms['form'].submit = function(){ window.__submitted = "
            "{ script: document.getElementById('action_script').value, "
            "custom: document.getElementById('amng_custom').value }; };"
        )
        page.get_by_role("button", name="保存并应用").click()
        submitted = page.evaluate("window.__submitted")
        assert submitted["script"] == "restart_asus_fullcone_nat1"
        custom_sent = json.loads(submitted["custom"])
        assert custom_sent["asus_fullcone_nat1_scope_devices"] == "aa:bb:cc:dd:ee:01"
        assert custom_sent["asus_fullcone_nat1_extra_cidrs"] == "192.168.2.0/24"
        assert custom_sent["asus_fullcone_nat1_stun_servers"].startswith("stun.cloudflare.com")
        assert custom_sent["asus_fullcone_nat1_reconcile_interval"] == "5"

        pending_status = build_status()
        pending_status["last_action"] = {
            "action": "stun",
            "ok": False,
            "pending": True,
            "message": "执行中",
            "message_en": "Running",
            "time": int(time.time()),
        }
        status_file.write_text(json.dumps(pending_status))
        page.evaluate("fcLoadStatus(false)")
        page.wait_for_function(
            "document.getElementById('action_result').textContent.includes('执行中')"
        )

        en = browser.new_page(viewport={"width": 1400, "height": 1200})
        en_errors = []
        en.on("pageerror", lambda e: en_errors.append(str(e)))
        en.goto(f"http://127.0.0.1:{port}/user5-en.asp", wait_until="load")
        en.wait_for_function(
            "document.getElementById('current_state').textContent !== '读取中'"
        )
        assert not en_errors, en_errors
        assert "Active" in en.locator("#current_state").inner_text()
        assert en.title() == "ASUS Router Full Cone (NAT1) Plugin"
        assert en.locator(".formfonttitle").inner_text() == "ASUS Router Full Cone (NAT1) Plugin"
        assert en.locator("#TopBanner .navigation dd a#CN").inner_text() == "简体中文"
        assert "Kernel release" in en.locator("#module_info").inner_text()
        assert "Upstream cone NAT" in en.locator("#upstream_info").inner_text()
        browser.close()

    server.shutdown()
    print("UI test passed")


if __name__ == "__main__":
    main()
