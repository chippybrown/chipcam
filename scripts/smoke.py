#!/usr/bin/env python3
"""Headless smoke test of the web UI: loads ChipCAM, fails on any console error, and saves
screenshots of the colour-coded toolpaths and of a mid-simulation carved sheet.

    python3 scripts/smoke.py [http://127.0.0.1:7842] [out-dir]

Needs Playwright for Python (pip install playwright) and Chrome/Chromium.
"""
import os, sys, time
from playwright.sync_api import sync_playwright

url = sys.argv[1] if len(sys.argv) > 1 else "http://127.0.0.1:7842/"
out = sys.argv[2] if len(sys.argv) > 2 else "screenshots"
os.makedirs(out, exist_ok=True)
chrome = next((p for p in ["/usr/bin/google-chrome", "/usr/bin/chromium", "/usr/bin/chromium-browser"] if os.path.exists(p)), None)

errors = []
with sync_playwright() as pw:
    b = pw.chromium.launch(executable_path=chrome, args=["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist", "--enable-webgl"])
    page = b.new_page(viewport={"width": 1680, "height": 980}, device_scale_factor=1)
    page.on("console", lambda m: errors.append(f"console.{m.type}: {m.text}") if m.type in ("error", "warning") else None)
    page.on("pageerror", lambda e: errors.append(f"pageerror: {e}"))
    page.goto(url)
    page.wait_for_function("window.chipcam && window.chipcam.ready", timeout=60000)
    time.sleep(1.5)
    st = page.evaluate("() => { const s = window.chipcam.state(); return { parts: s.parts.length, sheets: s.solve.sheets.map(x => [x.index, x.ops.length, x.moves.length / 12, x.tabs.length]) } }")
    print("state:", st)
    page.evaluate("() => window.chipcam.setView('iso')")
    time.sleep(1.0)
    page.screenshot(path=os.path.join(out, "01-toolpaths-iso.png"))
    # Zoom on the parts and run the simulation to 55 % of Sheet 1.
    page.evaluate("""() => {
      const cs = window.chipcam; cs.seek(0.55);
      document.querySelector('[data-layer=parts]').click();
    }""")
    page.evaluate("""() => { document.querySelector('[data-tab=ops]').click(); }""")
    time.sleep(0.5)
    page.evaluate("""async () => {
      const { sim } = window.chipcam;
      // Frame the carved area: the parts sit in the lower-left of the sheet.
      const THREEcam = null;
    }""")
    page.mouse.move(900, 500)
    for _ in range(6):
        page.mouse.wheel(0, -300)
        time.sleep(0.15)
    time.sleep(1.2)
    page.screenshot(path=os.path.join(out, "02-simulation-mid-cut.png"))
    page.evaluate("() => window.chipcam.seek(1.0)")
    page.evaluate("() => window.chipcam.setView('top')")
    time.sleep(1.2)
    page.screenshot(path=os.path.join(out, "03-simulation-done-top.png"))
    b.close()

bad = [e for e in errors if "GPU stall" not in e and "Automatic fallback to software WebGL" not in e]
print("console messages:", len(errors), "| errors:", len(bad))
for e in errors:
    print("  ", e[:300])
sys.exit(1 if bad else 0)
