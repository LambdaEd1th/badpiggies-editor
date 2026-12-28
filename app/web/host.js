// NSH installs the Rust logger. Keep only this player's lines, leaving its
// normal browser-console output (and any development log callback) intact.
export function createHost(player) {
  const capacity = 5000;
  const lines = new Array(capacity);
  let next = 0, count = 0, revision = 0;
  const previous = player.options.onLog;
  player.options.onLog = (level, message) => {
    previous?.(level, message);
    for (const line of String(message).split(/\r?\n/)) {
      lines[next] = `[${level === "log" ? "INFO" : level.toUpperCase()}] ${line}`;
      next = (next + 1) % capacity;
      count = Math.min(count + 1, capacity);
    }
    revision++;
  };
  return {
    call(name, args) {
      if (name === "files.download") {
        const url = new URL(args.url);
        if (url.protocol !== "blob:" || url.origin !== location.origin) {
          throw new Error("Expected a local object URL");
        }
        const link = document.createElement("a");
        link.href = url.href;
        link.download = args.name;
        link.click();
        // Browsers may start consuming a download after the click task ends.
        setTimeout(() => URL.revokeObjectURL(url.href), 30000);
        return null;
      }
      if (name === "logs.clear") {
        lines.fill(undefined);
        next = count = 0;
        return { revision: ++revision, text: "" };
      }
      if (name === "logs.read") {
        if (args === revision) return null;
        const start = (next - count + capacity) % capacity;
        const text = Array.from({ length: count }, (_, i) => lines[(start + i) % capacity]).join("\n");
        return { revision, text };
      }
      throw new Error("Unknown editor host call: " + name);
    },
  };
}
