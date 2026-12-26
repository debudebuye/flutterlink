// A simulation of the FlutterLink command line. The text matches the real output.
(() => {
  const output = document.getElementById("output");
  const screen = document.getElementById("screen");
  const phone = document.getElementById("phone");
  const form = document.getElementById("prompt");
  const input = document.getElementById("command");
  const picks = document.getElementById("picks");
  const buttons = picks.querySelectorAll("button");
  const appText = document.getElementById("app-text");
  const TEXTS = ["Hello", "Hello, hot reload", "Saved, and already here"];
  const still = matchMedia("(prefers-reduced-motion: reduce)").matches;

  const ADDRESS = "192.168.1.20:41235";
  const PHONE = `Google Pixel 7, Android 14 (API 34), ${ADDRESS}`;
  const HOME = "C:\\Users\\you\\dev";
  const projects = [
    ["shop_app", "1.4.0+12", "today"],
    ["habit_tracker", "0.9.2+3", "4 days ago"],
    ["weather_demo", "1.0.0+1", "3 months ago"],
  ];
  const state = { paired: false, connected: false, active: null, running: null };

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
  const show = () => { phone.dataset.state = state.running ? "running" : state.connected ? "connected" : "idle"; };
  const columns = (rows) => {
    const widths = rows[0].map((_, i) => Math.max(...rows.map((row) => row[i].length)));
    rows.forEach((row, index) => {
      const text = row.map((cell, i) => cell.padEnd(widths[i])).join("  ").trimEnd();
      add(text + "\n", index ? "span" : "b", "row");
    });
  };

  const control = async (done, pause) => {
    if (!state.running) {
      return fail("no app is running", "start one with `flutterlink run`; apps started elsewhere are not visible here");
    }
    await wait(pause);
    good(done, ` ${state.running} on ${ADDRESS}`);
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
      state.running = null;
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
        ["   #", "PROJECT", "VERSION", "EDITED", "FOLDER"],
        ...projects.map(([name, version, edited], index) => [
          `${state.active === name ? "*" : " "}  ${index + 1}`, name, version, edited, `${HOME}\\${name}`,
        ]),
      ]);
    },
    async project(...words) {
      const wanted = (words[0] === "select" ? words[1] : words[0]) ?? "";
      if (!wanted) return line("Usage: flutterlink project <NUMBER OR NAME>");
      const found = projects.find(([name]) => name === wanted.toLowerCase()) ?? projects[wanted - 1];
      if (!found) return fail(`no known project matches \`${wanted}\``, "run `flutterlink projects` to see names, or `flutterlink projects --scan` to search again");
      state.active = found[0];
      good("Active project:", ` ${found[0]}, ${HOME}\\${found[0]}`);
    },
    async run() {
      if (!state.active) {
        return fail("no project is selected", "run this inside a project, or choose one with `flutterlink project <name>`");
      }
      if (!state.paired) return fail("no device is connected", "connect a phone with `flutterlink pair`, or plug one in");
      state.connected = true;
      show();
      note(`Running ${state.active} on Pixel 7...`);
      await wait(500);
      line("Launching lib\\main.dart on Pixel 7 in debug mode...");
      note("Running Gradle task 'assembleDebug'...");
      await wait(1500);
      note("Installing build\\app\\outputs\\flutter-apk\\app-debug.apk...");
      await wait(700);
      state.running = state.active;
      document.getElementById("app-name").textContent = state.running;
      appText.textContent = TEXTS[0];
      show();
      good("The app is running.");
      note("(Demo: now use reload, restart or stop, as if from a second terminal.)");
    },
    async reload() {
      await control("Reloaded", 700);
      appText.textContent = TEXTS[(TEXTS.indexOf(appText.textContent) + 1) % TEXTS.length];
    },
    restart: () => control("Restarted", 1400),
    async stop() {
      await control("Stopped", 500);
      state.running = null;
      show();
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
      line("project <number or name>, run, reload, restart, stop, doctor");
    },
  };

  let busy = false;
  const lock = (on) => {
    busy = on;
    for (const button of buttons) button.disabled = on;
  };
  const execute = async (text, typed) => {
    const words = text.trim().replace(/^flutterlink\s+/, "").split(/\s+/).filter(Boolean);
    add("$", "b", "p");
    add(" flutterlink ");
    if (typed) add(words.join(" ")); else await type(words.join(" "), 35);
    line();
    const [name = "help", ...rest] = words;
    if (Object.hasOwn(commands, name)) await commands[name](...rest);
    else { fail(`'${name}' is not part of this demo`); await commands.help(); }
    line();
  };
  const run = async (text, typed) => {
    if (busy) return;
    lock(true);
    play.disabled = true;
    await execute(text, typed);
    play.disabled = false;
    lock(false);
  };

  // The whole workflow in about 30 seconds. The pauses are for reading, so they
  // stay when the visitor prefers less motion.
  const TOUR = [
    ["pair", "Pair once, with the code on the phone."],
    ["projects", "FlutterLink finds the Flutter apps on your computer."],
    ["project shop_app", "Choose one. It is remembered."],
    ["run", "Build the app and open it on the phone, from any folder."],
    ["reload", "Change your code, then reload. The app keeps its state."],
    ["restart", "Restart when you want fresh state."],
    ["stop", "Stop it. Next time, you only need flutterlink run."],
  ];
  const play = document.getElementById("play");
  const caption = document.getElementById("caption");
  const PLAY = play.textContent;
  const INTRO = caption.textContent;
  let endPause = null;
  let touring = false;
  const pause = (ms) => new Promise((done) => {
    const timer = setTimeout(done, ms);
    endPause = () => { clearTimeout(timer); done(); };
  });
  const tour = async () => {
    touring = true;
    lock(true);
    play.textContent = "Stop";
    Object.assign(state, { paired: false, connected: false, active: null, running: null });
    output.textContent = "";
    show();
    for (const [index, [command, text]] of TOUR.entries()) {
      caption.textContent = `${index + 1} of ${TOUR.length}: ${text}`;
      await pause(1000);
      if (!touring) break;
      await execute(command, false);
      if (!touring) break;
      await pause(1600);
      if (!touring) break;
    }
    if (!touring) caption.textContent = INTRO;
    touring = false;
    play.textContent = PLAY;
    play.disabled = false;
    lock(false);
  };
  play.addEventListener("click", () => {
    if (touring) {
      // A command that has begun is finished first.
      touring = false;
      play.disabled = true;
      endPause();
    } else if (!busy) {
      tour();
    }
  });

  document.getElementById("tour").hidden = false;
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
