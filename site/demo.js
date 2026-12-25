// A simulation of the FlutterLink command line. The text matches the real output.
(() => {
  const output = document.getElementById("output");
  const screen = document.getElementById("screen");
  const phone = document.getElementById("phone");
  const form = document.getElementById("prompt");
  const input = document.getElementById("command");
  const picks = document.getElementById("picks");
  const still = matchMedia("(prefers-reduced-motion: reduce)").matches;

  const ADDRESS = "192.168.1.20:41235";
  const PHONE = `Google Pixel 7, Android 14 (API 34), ${ADDRESS}`;
  const HOME = "C:\\Users\\you\\dev";
  const projects = [
    ["shop_app", "1.4.0+12", "today"],
    ["habit_tracker", "0.9.2+3", "4 days ago"],
    ["weather_demo", "1.0.0+1", "3 months ago"],
  ];
  const state = { paired: false, connected: false, active: null };

  const wait = (ms) => new Promise((done) => setTimeout(done, still ? 0 : ms));
  const add = (text, tag, name) => {
    const node = tag ? document.createElement(tag) : document.createTextNode("");
    node.textContent = text;
    if (name) node.className = name;
    output.append(node);
    screen.scrollTop = screen.scrollHeight;
  };
  const line = (text = "") => add(text + "\n");
  const note = (text) => add(text + "\n", "i");
  const good = (word, rest = "") => { add(word, "b", "ok"); line(rest); };
  const hint = (text) => { add("  "); add("try:", "b", "try"); line(` ${text}`); };
  const fail = (text, next) => { add("error:", "b", "err"); line(` ${text}`); if (next) hint(next); };
  const type = async (text, pace) => {
    for (const letter of text) { add(letter); await wait(pace); }
  };
  const show = () => { phone.dataset.state = state.connected ? "connected" : "idle"; };
  const columns = (rows) => {
    const widths = rows[0].map((_, i) => Math.max(...rows.map((row) => row[i].length)));
    rows.forEach((row, index) => {
      const text = row.map((cell, i) => cell.padEnd(widths[i])).join("  ").trimEnd();
      add(text + "\n", index ? "span" : "b", "row");
    });
  };

  const commands = {
    async pair() {
      phone.dataset.state = "pairing";
      note("Looking for a phone with its pairing screen open...");
      await wait(1100);
      add("Pairing code shown on 192.168.1.20:37251: ");
      await wait(700);
      await type("482915", 130);
      line();
      note("Pairing with 192.168.1.20:37251...");
      await wait(1000);
      state.paired = state.connected = true;
      show();
      good("Paired.");
      good("Connected to", ` ${PHONE}`);
    },
    async connect() {
      note("Connecting...");
      await wait(800);
      if (!state.paired) {
        fail("no wireless device was found", "turn on Wireless debugging on the phone; use `flutterlink pair` for a new device");
        return;
      }
      good(state.connected ? "Already connected to" : "Connected to", ` ${PHONE}`);
      state.connected = true;
      show();
    },
    async disconnect() {
      if (!state.connected) return fail("no wireless device is connected");
      state.connected = false;
      show();
      line(`Disconnected ${ADDRESS}`);
    },
    async devices() {
      await wait(250);
      if (!state.connected) {
        line("No devices connected.");
        return hint("connect a device with USB debugging or wireless debugging enabled");
      }
      columns([
        ["DEVICE", "ANDROID", "CONNECTION", "STATE", "SERIAL"],
        ["Google Pixel 7", "14 (API 34)", "Wi-Fi", "ready", ADDRESS],
      ]);
    },
    async projects() {
      note("Reading projects...");
      await wait(600);
      columns([
        ["  PROJECT", "VERSION", "EDITED", "FOLDER"],
        ...projects.map(([name, version, edited]) => [
          `${state.active === name ? "*" : " "} ${name}`, version, edited, `${HOME}\\${name}`,
        ]),
      ]);
    },
    async project(action, name) {
      if (action !== "select" || !name) return line("Usage: flutterlink project select <PROJECT>");
      const found = projects.find(([known]) => known === name.toLowerCase());
      if (!found) return fail(`no known project matches \`${name}\``, "run `flutterlink projects` to see names");
      state.active = found[0];
      good("Active project:", ` ${found[0]}, ${HOME}\\${found[0]}`);
    },
    async doctor() {
      const row = (name, text) => { add("ok     ", "b", "ok"); line(`${name.padEnd(13)}${text}`); };
      await wait(300);
      row("Flutter", "3.32.7 stable, C:\\flutter (from PATH)");
      row("Android SDK", "C:\\Users\\you\\AppData\\Local\\Android\\Sdk (from ANDROID_HOME)");
      row("ADB", "35.0.2, ...\\platform-tools\\adb.exe (from ANDROID_HOME)");
      if (state.connected) return row("Devices", "1 ready, 0 not ready");
      add("warn   ", "b", "try");
      line("Devices      none connected");
    },
    async help() {
      line("In this demo: pair, connect, disconnect, devices, projects,");
      line("project select <name>, doctor");
    },
  };

  let busy = false;
  const run = async (text, typed) => {
    const words = text.trim().replace(/^flutterlink\s+/, "").split(/\s+/).filter(Boolean);
    if (busy) return;
    busy = true;
    for (const button of picks.children) button.disabled = true;
    add("$", "b", "p");
    add(" flutterlink ");
    if (typed) add(words.join(" ")); else await type(words.join(" "), 35);
    line();
    const [name = "help", ...rest] = words;
    if (Object.hasOwn(commands, name)) await commands[name](...rest);
    else { fail(`'${name}' is not part of this demo`); await commands.help(); }
    line();
    for (const button of picks.children) button.disabled = false;
    busy = false;
  };

  form.hidden = picks.hidden = false;
  form.addEventListener("submit", (event) => {
    event.preventDefault();
    if (busy) return;
    run(input.value, true);
    input.value = "";
  });
  picks.addEventListener("click", (event) => {
    const button = event.target.closest("button");
    if (button) run(button.dataset.run, false);
  });

  output.textContent = "";
  show();
  run("pair", false);
})();
