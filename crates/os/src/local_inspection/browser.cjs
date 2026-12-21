const { createServer } = require("node:net");
const { request } = require("node:http");

const [playwrightDirectory, chromiumExecutable, localUrl, waitMilliseconds, captureScreenshot, clickText] = process.argv.slice(1);
const { chromium } = require(playwrightDirectory);
const authorizedOrigin = new URL(localUrl).origin;
const maximumResourceBytes = 4 * 1024 * 1024;
const maximumTotalResourceBytes = 24 * 1024 * 1024;
let totalResourceBytes = 0;

function fetchLocalResource(resourceUrl, method) {
    return new Promise((resolve, reject) => {
        const resourceRequest = request(resourceUrl, { method, timeout: 5000 }, response => {
            if (response.statusCode >= 300 && response.statusCode < 400) {
                response.destroy();
                reject(new Error("Redirects are disabled during local inspection"));
                return;
            }
            const resourceChunks = [];
            let resourceByteCount = 0;
            response.on("data", chunk => {
                resourceByteCount += chunk.length;
                totalResourceBytes += chunk.length;
                if (resourceByteCount > maximumResourceBytes || totalResourceBytes > maximumTotalResourceBytes) {
                    response.destroy(new Error("Local inspection resource budget exceeded"));
                    return;
                }
                resourceChunks.push(chunk);
            });
            response.on("error", reject);
            response.on("end", () => {
                const headers = Object.fromEntries(Object.entries(response.headers).filter(([name, value]) =>
                    typeof value === "string" && !["transfer-encoding", "connection", "content-length", "location", "set-cookie"].includes(name)
                ));
                resolve({ status: response.statusCode, headers, body: Buffer.concat(resourceChunks) });
            });
        });
        resourceRequest.on("timeout", () => resourceRequest.destroy(new Error("Local inspection request timed out")));
        resourceRequest.on("error", reject);
        resourceRequest.end();
    });
}

async function inspect() {
    const blockingProxy = createServer(socket => socket.destroy());
    await new Promise((resolve, reject) => {
        blockingProxy.once("error", reject);
        blockingProxy.listen(0, "127.0.0.1", resolve);
    });
    let browser;
    try {
        browser = await chromium.launch({
            executablePath: chromiumExecutable,
            headless: true,
            chromiumSandbox: true,
            proxy: { server: "http://127.0.0.1:" + blockingProxy.address().port, bypass: "<-loopback>" },
            args: [
                "--disable-gpu",
                "--disable-dev-shm-usage",
                "--disable-background-networking",
                "--disable-quic",
                "--force-webrtc-ip-handling-policy=disable_non_proxied_udp",
                "--host-resolver-rules=MAP * ~NOTFOUND"
            ],
            timeout: 6000
        });
        const context = await browser.newContext({
            viewport: { width: 800, height: 600 },
            serviceWorkers: "block",
            acceptDownloads: false
        });
        await context.routeWebSocket("**/*", webSocket => webSocket.close());
        await context.route("**/*", async route => {
            try {
                const navigationRequest = route.request();
                const resourceUrl = new URL(navigationRequest.url());
                if (resourceUrl.origin !== authorizedOrigin || resourceUrl.username || resourceUrl.password ||
                    !["GET", "HEAD"].includes(navigationRequest.method())) {
                    await route.abort();
                    return;
                }
                await route.fulfill(await fetchLocalResource(resourceUrl, navigationRequest.method()));
            } catch {
                await route.abort().catch(() => {});
            }
        });
        const page = await context.newPage();
        const consoleErrors = [];
        const pageErrors = [];
        page.on("console", message => {
            if (message.type() === "error" && consoleErrors.length < 12) consoleErrors.push(message.text().slice(0, 500));
        });
        page.on("pageerror", error => {
            if (pageErrors.length < 12) pageErrors.push(error.message.slice(0, 500));
        });
        const response = await page.goto(localUrl, { waitUntil: "domcontentloaded", timeout: 5000 });
        await page.waitForTimeout(Number(waitMilliseconds));
        let beforeText = null;
        let interactionError = null;
        if (clickText) {
            beforeText = await page.locator("body").innerText({ timeout: 1000 }).then(text => text.slice(0, 4096));
            try {
                const visibleElement = page.getByText(clickText, { exact: true }).filter({ visible: true }).first();
                await visibleElement.click({ timeout: 1500 });
                await page.waitForTimeout(300);
            } catch {
                interactionError = "No visible matching element could be clicked";
            }
        }
        const inspection = await page.evaluate(() => {
            const root = document.querySelector("#root");
            return {
                title: document.title.slice(0, 256),
                visible_text: (document.body?.innerText || "").slice(0, 4096),
                root_is_empty: root ? root.children.length === 0 && !root.textContent.trim() : null,
                vite_error_overlay_detected: !!document.querySelector("vite-error-overlay")
            };
        });
        let screenshot = null;
        if (captureScreenshot === "true") {
            try {
                let screenshotBytes = await page.screenshot({ type: "jpeg", quality: 75, timeout: 2000 });
                if (screenshotBytes.length > 150 * 1024) {
                    screenshotBytes = await page.screenshot({ type: "jpeg", quality: 40, timeout: 2000 });
                }
                if (screenshotBytes.length <= 150 * 1024) screenshot = screenshotBytes.toString("base64");
            } catch {}
        }
        process.stdout.write(JSON.stringify({
            inspection: {
                mode: screenshot ? "visual" : "dom_text",
                http_status: response?.status() || 0,
                content_type: response?.headers()["content-type"] || "",
                body_excerpt: "",
                ...inspection,
                before_text: beforeText,
                after_text: clickText ? inspection.visible_text : null,
                interaction_error: interactionError,
                console_errors: consoleErrors,
                page_errors: pageErrors
            },
            screenshot
        }));
    } finally {
        if (browser) await browser.close();
        blockingProxy.close();
    }
}

inspect().catch(error => {
    process.stderr.write(String(error));
    process.exitCode = 1;
});
