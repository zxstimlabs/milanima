// Puts a figure's joints on its picture by clicking, and writes the list that `forge puff` reads.

/** The joints the movements know, each after the one it hangs on. */
const JOINTS = [
  ["hips", "-"],
  ["chest", "hips"],
  ["neck", "chest"],
  ["head", "neck"],
  ["crown", "head"],
  ...["L", "R"].flatMap((side) => [
    [`upper_arm.${side}`, "chest"],
    [`forearm.${side}`, `upper_arm.${side}`],
    [`hand.${side}`, `forearm.${side}`],
    [`fingers.${side}`, `hand.${side}`],
  ]),
  ...["L", "R"].flatMap((side) => [
    [`thigh.${side}`, "hips"],
    [`shin.${side}`, `thigh.${side}`],
    [`foot.${side}`, `shin.${side}`],
    [`toe.${side}`, `foot.${side}`],
  ]),
];
const BEGIN = ["name Someone", "height 1", "depth 0.8", "moves idle wave nod cheer bow"];

const get = (id) => document.querySelector(`#${id}`);
const [picture, bones, next, list, paper] = ["picture", "bones", "next", "list", "paper"].map(get);

/** Joints by name: their parent, their place in pixels, and whether they only mirror the other side so far. */
let joints = new Map();
let others = BEGIN;
let held = null;

const other = (name) =>
  name.endsWith(".L") ? `${name.slice(0, -1)}R` : name.endsWith(".R") ? `${name.slice(0, -1)}L` : null;
const missing = () => JOINTS.find(([name]) => !joints.has(name));

function read(text) {
  joints = new Map();
  others = [];
  for (const line of text.split("\n")) {
    const [word, name, parent, x, y] = line.split("#")[0].trim().split(/\s+/);
    if (word === "joint") joints.set(name, { parent, x: Number(x), y: Number(y) });
    else if (line.trim() || others.length) others.push(line);
  }
  while (others.at(-1)?.trim() === "") others.pop();
}

const write = () =>
  [
    ...others,
    "",
    ...[...joints].map(([name, j]) => `joint ${name} ${j.parent} ${Math.round(j.x)} ${Math.round(j.y)}`),
    "",
  ].join("\n");

function draw() {
  const { naturalWidth: w, naturalHeight: h } = picture;
  bones.setAttribute("viewBox", `0 0 ${w} ${h}`);
  const size = Math.max(w, h) / 90;
  const lines = [...joints].flatMap(([, j]) => {
    const from = joints.get(j.parent);
    return from ? [`<line x1="${from.x}" y1="${from.y}" x2="${j.x}" y2="${j.y}" stroke-width="${size / 2.5}" />`] : [];
  });
  const dots = [...joints].map(
    ([, j]) =>
      `<circle cx="${j.x}" cy="${j.y}" r="${size}" class="${j.guess ? "guess" : ""}" stroke-width="${size / 4}" />`,
  );
  bones.innerHTML = [...lines, ...dots].join("");
  const [name] = missing() ?? [];
  next.textContent = name ? `Next: ${name}` : "Every joint has a place.";
}

function put(name, x, y) {
  const parent = joints.get(name)?.parent ?? JOINTS.find(([n]) => n === name)[1];
  joints.set(name, { parent, x, y });
  const [twin, hips] = [other(name), joints.get("hips")];
  if (twin && hips && (joints.get(twin)?.guess ?? true)) {
    joints.set(twin, { parent: other(parent) ?? parent, x: 2 * hips.x - x, y, guess: true });
  }
}

function change() {
  // The list stays in the usual order, whatever order the joints were placed in.
  const place = (name) => JOINTS.findIndex(([n]) => n === name);
  joints = new Map([...joints].sort(([a], [b]) => place(a) - place(b)));
  list.value = write();
  draw();
}

const at = (event) => {
  const box = picture.getBoundingClientRect();
  return [
    ((event.clientX - box.left) / box.width) * picture.naturalWidth,
    ((event.clientY - box.top) / box.height) * picture.naturalHeight,
  ];
};

paper.addEventListener("pointerdown", (event) => {
  event.preventDefault();
  const [x, y] = at(event);
  const near = [...joints].map(([name, j]) => [Math.hypot(j.x - x, j.y - y), name]).sort((a, b) => a[0] - b[0])[0];
  held = near && near[0] < picture.naturalWidth / 40 ? near[1] : missing()?.[0];
  if (!held) return;
  paper.setPointerCapture(event.pointerId);
  put(held, x, y);
  change();
});
paper.addEventListener("pointermove", (event) => {
  if (!held) return;
  put(held, ...at(event));
  change();
});
for (const end of ["pointerup", "pointercancel"]) paper.addEventListener(end, () => (held = null));

list.addEventListener("input", () => (read(list.value), draw()));
get("again").addEventListener("click", () => ((joints = new Map()), change()));
get("open-list").addEventListener("change", async ({ target }) => {
  if (!target.files[0]) return;
  read((list.value = await target.files[0].text()));
  draw();
});
get("open-picture").addEventListener("change", ({ target }) => {
  if (!target.files[0]) return;
  picture.src = URL.createObjectURL(target.files[0]);
  [joints, others] = [new Map(), BEGIN];
  picture.addEventListener("load", change, { once: true });
});
get("save").addEventListener("click", () => {
  const link = document.createElement("a");
  link.href = URL.createObjectURL(new Blob([list.value], { type: "text/plain" }));
  link.download = "places.txt";
  link.click();
});

picture.src = "/pip.png";
await picture.decode();
read((list.value = await (await fetch("/pip.txt")).text()));
draw();
