// Plays the page of a new game in a headless browser, saves a picture of it and checks what it drew.
//
//     node play_page.js <address> <picture.png>
//
// The address must give the game the arguments `--frames N --exit`, which make it end with a line of
// JSON about the run. Needs Playwright and its Chromium.

const fs = require("node:fs");
const { chromium } = require("playwright");

const TIMEOUT_MS = 120_000;
const PICTURE_FRAME = 60; // well before the game ends
const SIZE = { width: 1280, height: 720 }; // the design size of the engine's starter game
// where that game draws, and more than an outline must be drawn in each
const PARTS = [
    { name: "sprite", left: 512, top: 172, right: 768, bottom: 428, leastPixels: 5000 },
    { name: "line of text", left: 440, top: 480, right: 840, bottom: 560, leastPixels: 500 },
];
// those of the engine's own tools/tests/web_smoke.py
const BROWSER_ARGUMENTS = [
    "--disable-gpu-sandbox",
    "--enable-unsafe-webgpu",
    "--enable-features=Vulkan",
    "--use-angle=swiftshader",
    "--use-vulkan=swiftshader",
];

// Runs in the page, before its own scripts. Copies the texture of one frame's canvas, as a screenshot
// of a WebGPU canvas is blank in a headless browser without a GPU.
function takePicture({ frame, parts }) {
    let canvasContext;
    let configuration;
    const configure = GPUCanvasContext.prototype.configure;
    GPUCanvasContext.prototype.configure = function (options) {
        canvasContext = this;
        const usage = (options.usage ?? GPUTextureUsage.RENDER_ATTACHMENT) | GPUTextureUsage.COPY_SRC;
        configuration = { ...options, usage };
        return configure.call(this, configuration);
    };

    async function copyCanvas() {
        const { device, format } = configuration;
        const texture = canvasContext.getCurrentTexture(); // lasts until the frame ends
        const { width, height } = texture;
        const bytesPerRow = Math.ceil((width * 4) / 256) * 256; // WebGPU's row alignment
        const buffer = device.createBuffer({
            size: bytesPerRow * height,
            usage: GPUBufferUsage.COPY_DST | GPUBufferUsage.MAP_READ,
        });
        const encoder = device.createCommandEncoder();
        encoder.copyTextureToBuffer({ texture }, { buffer, bytesPerRow }, [width, height]);
        device.queue.submit([encoder.finish()]);
        await buffer.mapAsync(GPUMapMode.READ);

        const source = new Uint8Array(buffer.getMappedRange());
        const image = new ImageData(width, height);
        const order = format.startsWith("bgra") ? [2, 1, 0] : [0, 1, 2];
        for (let row = 0; row < height; row += 1) {
            for (let column = 0; column < width; column += 1) {
                const from = row * bytesPerRow + column * 4;
                const pixel = order.map((channel) => source[from + channel]);
                image.data.set([...pixel, 255], (row * width + column) * 4);
            }
        }
        return image;
    }

    /** How many pixels of a part differ from the top left one, which is background. */
    function countDrawn(image, { left, top, right, bottom }) {
        const pixels = new Uint32Array(image.data.buffer);
        let drawn = 0;
        for (let row = top; row < bottom; row += 1) {
            for (let column = left; column < right; column += 1) {
                drawn += pixels[row * image.width + column] === pixels[0] ? 0 : 1;
            }
        }
        return drawn;
    }

    async function describePicture() {
        const image = await copyCanvas();
        const canvas = document.createElement("canvas");
        canvas.width = image.width;
        canvas.height = image.height;
        canvas.getContext("2d").putImageData(image, 0, 0);
        const drawn = parts.map((part) => countDrawn(image, part));
        return { png: canvas.toDataURL("image/png").split(",")[1], drawn };
    }

    window.picture = new Promise((resolve, reject) => {
        const requestFrame = window.requestAnimationFrame.bind(window);
        let framesLeft = frame;
        window.requestAnimationFrame = (draw) =>
            requestFrame((time) => {
                draw(time);
                framesLeft -= 1;
                if (framesLeft === 0) {
                    describePicture().then(resolve, reject);
                }
            });
    });
}

async function play(page, address, pictureFile) {
    const printed = [];
    page.on("console", (message) => printed.push(message.text()));
    page.on("pageerror", (error) => printed.push(String(error)));
    try {
        const ended = page.waitForEvent("console", {
            predicate: (message) => message.text().startsWith('{"app"'),
            timeout: TIMEOUT_MS,
        });
        ended.catch(() => {}); // awaited below, unless the page fails to open
        await page.addInitScript(takePicture, { frame: PICTURE_FRAME, parts: PARTS });
        await page.goto(address);
        const summary = JSON.parse((await ended).text());
        console.log(JSON.stringify(summary));
        const { png, drawn } = await page.evaluate(() => window.picture);
        fs.writeFileSync(pictureFile, Buffer.from(png, "base64"));

        const problems = ["script_errors", "gpu_errors"]
            .filter((key) => summary[key] !== 0)
            .map((key) => `${key} is ${summary[key]}`);
        PARTS.forEach(({ name, leastPixels }, index) => {
            if (drawn[index] < leastPixels) {
                problems.push(`${drawn[index]} pixels are drawn where the ${name} should be`);
            }
        });
        if (problems.length > 0) {
            throw new Error(problems.join("; "));
        }
    } catch (error) {
        console.error(`the page printed:\n${printed.join("\n")}`);
        throw error;
    }
}

async function main() {
    const [address, pictureFile] = process.argv.slice(2);
    const browser = await chromium.launch({
        channel: "chromium", // the whole browser: the smaller one Playwright prefers is another program
        args: BROWSER_ARGUMENTS,
    });
    try {
        await play(await browser.newPage({ viewport: SIZE }), address, pictureFile);
    } finally {
        await browser.close();
    }
}

main().catch((error) => {
    console.error(error);
    process.exitCode = 1;
});
