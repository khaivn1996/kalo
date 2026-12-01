"""Optional Chromium smoke test: pip install playwright; playwright install chromium."""
import json
import os
import subprocess
import sys
from urllib.parse import urlsplit
from urllib.request import Request, urlopen

from playwright.sync_api import expect, sync_playwright


def check(browser, url):
    first = browser.new_page(viewport={"width": 1280, "height": 780})
    mobile = browser.new_context(viewport={"width": 390, "height": 844})
    second = mobile.new_page()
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

    mobile.set_offline(True)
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

    expect(second.get_by_role("log").get_by_text(message, exact=True)).to_have_count(0)
    assert first.request.post(url + "/api/threads/3/demo", data={}).ok
    mobile.set_offline(False)
    expect(second.get_by_role("log").get_by_text(message, exact=True)).to_be_visible()
    expect(second.get_by_role("log").get_by_text(message, exact=True)).to_have_count(1)
    expect(second.get_by_role("log").get_by_text(sample, exact=True)).to_be_visible()
    second.get_by_role("button", name="Quay lại").click()
    expect(second.get_by_role("searchbox")).to_be_focused()
    other = second.get_by_role("button", name="Hải Nguyễn", exact=False)
    expect(other.locator(".badge")).to_have_text("2")
    other.click()
    expect(second.get_by_role("log").get_by_text(sample, exact=True)).to_be_visible()
    second.get_by_role("button", name="Quay lại").click()
    expect(other.locator(".badge")).to_have_count(0)

    # Model the event order of an IME confirming composition, not a physical Windows IME.
    vietnamese = "Tiếng Việt có dấu"
    composer.fill(vietnamese)
    assert composer.evaluate("""input => {
        input.dispatchEvent(new CompositionEvent("compositionstart", { bubbles: true }));
        input.dispatchEvent(new KeyboardEvent("keydown", {
            key: "Enter", isComposing: true, bubbles: true
        }));
        input.dispatchEvent(new CompositionEvent("compositionend", { bubbles: true }));
        return input.form.dispatchEvent(new Event("submit", { cancelable: true, bubbles: true }));
    }""") is False
    expect(composer).to_have_value(vietnamese)
    expect(first.get_by_role("log").get_by_text(vietnamese, exact=True)).to_have_count(0)
    composer.press("Enter")
    expect(first.get_by_role("log").get_by_text(vietnamese, exact=True)).to_have_count(1)
    assert not errors, errors


def idle_traffic(browser, url):
    """Return GET count, response body bytes, and not-modified count over three polls."""
    page = browser.new_page(viewport={"width": 1280, "height": 780})
    for index in range(100):
        reply = page.request.post(
            url + "/api/threads/1/messages",
            data={"text": f"Tin giả {index:03d}: " + "á" * 200},
        )
        assert reply.ok
    page.goto(url)
    expect(page.locator(".bubble")).to_have_count(100)
    page.wait_for_timeout(2_850)  # Allow the initial read acknowledgement and selection to settle.
    responses = []

    def capture(response):
        if response.request.method == "GET" and "/api/" in response.url:
            responses.append(response)

    page.on("response", capture)
    page.wait_for_timeout(7_650)
    page.remove_listener("response", capture)
    report = {
        "gets": len(responses),
        "body_bytes": sum(len(response.body()) for response in responses if response.status == 200),
        "not_modified": sum(response.status == 304 for response in responses),
    }
    page.close()
    return report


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
                if "--measure-idle" in sys.argv:
                    print(json.dumps(idle_traffic(browser, url)))
                else:
                    check(browser, url)
                    stats = idle_traffic(browser, url)
                    assert 2 <= stats["gets"] <= 4, stats
                    assert stats["gets"] == stats["not_modified"] and stats["body_bytes"] == 0, stats
                    print(json.dumps(stats))
            finally:
                browser.close()
    finally:
        process.terminate()
        process.wait(timeout=5)
    print("Desktop/mobile demo smoke test passed.")


if __name__ == "__main__":
    main()
