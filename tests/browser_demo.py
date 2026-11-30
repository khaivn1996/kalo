"""Optional Chromium smoke test: pip install playwright; playwright install chromium."""
import os
import subprocess
import sys
from urllib.parse import urlsplit
from urllib.request import Request, urlopen

from playwright.sync_api import expect, sync_playwright


def check(browser, url):
    first = browser.new_page(viewport={"width": 1280, "height": 780})
    second = browser.new_page(viewport={"width": 390, "height": 844})
    errors = []
    first.on("pageerror", lambda error: errors.append(str(error)))
    second.on("pageerror", lambda error: errors.append(str(error)))
    for page in (first, second):
        page.goto(url)
    expect(first.get_by_role("heading", name="Minh Anh")).to_be_visible()
    expect(second.get_by_role("heading", name="Tin nhắn")).to_be_visible()

    first.get_by_role("searchbox").fill("thiết kế")
    expect(first.locator(".thread")).to_have_count(1)
    first.get_by_role("button", name="Nhóm thiết kế", exact=False).click()
    expect(first.get_by_role("heading", name="Nhóm thiết kế")).to_be_visible()

    mobile_thread = second.get_by_role("button", name="Nhóm thiết kế", exact=False)
    mobile_thread.click()
    expect(second.get_by_role("heading", name="Nhóm thiết kế")).to_be_visible()

    message = "Chào! <img src=x onerror=alert(1)>"
    composer = first.get_by_role("textbox", name="Soạn tin nhắn")
    composer.fill(message)
    composer.press("Enter")
    expect(first.get_by_role("log").get_by_text(message, exact=True)).to_be_visible()
    expect(first.locator(".bubble img")).to_have_count(0)

    first.get_by_role("button", name="Nhận tin mẫu").click()
    sample = "Đây là tin nhắn đến mô phỏng. Bạn đã thử thành công!"
    expect(first.get_by_role("log").get_by_text(sample, exact=True)).to_be_visible()
    first.get_by_role("button", name="Nhận tin mẫu").click()
    expect(first.get_by_role("log").get_by_text(sample, exact=True)).to_have_count(1)

    expect(second.get_by_role("log").get_by_text(message, exact=True)).to_be_visible()
    expect(second.get_by_role("log").get_by_text(sample, exact=True)).to_be_visible()
    second.get_by_role("button", name="Quay lại").click()
    expect(second.get_by_role("searchbox")).to_be_focused()
    assert not errors, errors


def main():
    binary = sys.argv[1] if len(sys.argv) > 1 else "target/release/kola"
    process = subprocess.Popen(
        [binary, "--no-open"],
        stdout=subprocess.PIPE,
        text=True,
        env=os.environ | {"KOLA_PORT": "0"},
    )
    try:
        url = process.stdout.readline().removeprefix("Kola Demo: ").strip()
        assert urlsplit(url).hostname == "127.0.0.1", url
        with urlopen(Request(url, headers={"Accept": "text/html"}), timeout=5) as response:
            assert response.status == 200
        options = {"headless": True}
        if executable := os.environ.get("CHROMIUM_PATH"):
            options["executable_path"] = executable
        with sync_playwright() as playwright:
            browser = playwright.chromium.launch(**options)
            try:
                check(browser, url)
            finally:
                browser.close()
    finally:
        process.terminate()
        process.wait(timeout=5)
    print("Desktop/mobile demo smoke test passed.")


if __name__ == "__main__":
    main()
