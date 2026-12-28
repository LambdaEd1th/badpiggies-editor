function mountContraptionPreview(canvas, dispatch) {
    const assets = window.bpRendererAssets;
    window.bpContraptionPreview?.destroy();
    window.bpEditorCanvas?.destroy();

    const send = (message) => {
        if (!destroyed) dispatch(message);
    };

    let handle = null;
    let currentCanvas = null;
    let pendingPreview = null;
    let animationFrame = 0;
    let framePending = false;
    let resizeObserver = null;
    let disconnectObserver = null;
    let destroyed = false;

    function canvasSize(canvas) {
        const rect = canvas.getBoundingClientRect();
        return {
            width: Math.max(1, Math.round(rect.width)),
            height: Math.max(1, Math.round(rect.height)),
        };
    }

    function resolveDarkMode(theme) {
        return theme === "dark" || (
            theme === "system" &&
            window.matchMedia?.("(prefers-color-scheme: dark)").matches
        );
    }

    function requestFrame() {
        if (!handle || framePending || destroyed) return;
        framePending = true;
        animationFrame = requestAnimationFrame((timestamp) => {
            animationFrame = 0;
            framePending = false;
            if (!handle || destroyed) return;
            try {
                handle.frame(timestamp);
                if (handle.needs_repaint()) requestFrame();
            } catch (error) {
                reportError(error);
            }
        });
    }

    function deliverPreview(payload) {
        pendingPreview = payload;
        if (!handle) return;
        handle.set_contraption_preview({
            parts: payload.parts,
            dark_mode: resolveDarkMode(payload.theme),
        });
        requestFrame();
    }

    function reportError(error) {
        const message = error instanceof Error ? error.message : String(error);
        console.error("Bad Piggies contraption preview:", error);
        currentCanvas?.classList.remove("renderer-loading", "renderer-ready");
        currentCanvas?.classList.add("renderer-error");
        send({ type: "error", message: `Contraption preview failed: ${message}` });
    }

    const runtime = {
        render: deliverPreview,
        destroy() {
            destroyed = true;
            if (animationFrame) cancelAnimationFrame(animationFrame);
            animationFrame = 0;
            framePending = false;
            resizeObserver?.disconnect();
            resizeObserver = null;
            disconnectObserver?.disconnect();
            disconnectObserver = null;
            currentCanvas?.remove();
            handle?.destroy();
            handle = null;
            if (window.bpContraptionPreview === runtime) {
                window.bpContraptionPreview = null;
            }
        },
    };
    window.bpContraptionPreview = runtime;

    async function start() {
      try {
        currentCanvas = canvas;
        if (!currentCanvas) throw new Error("preview canvas is unavailable");
        currentCanvas.classList.add("renderer-loading");
        disconnectObserver = new MutationObserver(() => {
            if (!currentCanvas?.isConnected) runtime.destroy();
        });
        disconnectObserver.observe(document.body, { childList: true, subtree: true });
        const renderer = await assets.load();
        if (destroyed) return;

        const starting = new renderer.RendererHandle();
        await starting.start(currentCanvas, assets.root);
        if (destroyed) {
            starting.destroy();
            return;
        }
        handle = starting;

        const resize = () => {
            if (!handle) return;
            const size = canvasSize(currentCanvas);
            handle.resize(size.width, size.height);
            requestFrame();
        };
        resizeObserver = new ResizeObserver(resize);
        resizeObserver.observe(currentCanvas);
        resize();
        if (pendingPreview) deliverPreview(pendingPreview);

        currentCanvas.classList.remove("renderer-loading", "renderer-error");
        currentCanvas.classList.add("renderer-ready");
        send({ type: "ready" });
      } catch (error) {
        if (!destroyed) reportError(error);
      }
    }
    void start();
    return runtime;
}
