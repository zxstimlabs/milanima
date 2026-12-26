// Shows a .mila file. Pip to begin with; open or drop another one to see it instead.

import { Stage } from "/player/index.js";

const [name, moves, says] = ["#name", "#moves", "#says"].map((id) => document.querySelector(id));
const stage = await Stage.create(document.querySelector("#stage"), { background: "clear" });
let shown = null;

async function show(file) {
  const next = await stage.add(file);
  if (shown) stage.remove(shown);
  shown = next;
  stage.see(next);
  name.textContent = next.name;
  moves.replaceChildren(
    ...next.gestures.map((move) => {
      const button = document.createElement("button");
      button.textContent = button.dataset.move = move;
      button.addEventListener("click", () => next.play(move));
      return button;
    }),
  );
  says.textContent = "";
}

const open = async (file) => show(await file.arrayBuffer()).catch((error) => (says.textContent = error.message));
document.querySelector("#open").addEventListener("change", ({ target }) => target.files[0] && open(target.files[0]));
addEventListener("dragover", (event) => event.preventDefault());
addEventListener("drop", (event) => {
  event.preventDefault();
  if (event.dataTransfer.files[0]) open(event.dataTransfer.files[0]);
});

// Dragging turns the figure.
let turned = 0;
stage.canvas.addEventListener("pointerdown", (event) => stage.canvas.setPointerCapture(event.pointerId));
stage.canvas.addEventListener("pointermove", (event) => {
  if (event.buttons) stage.orbit((turned -= event.movementX * 0.01), 0);
});

await show("/pip.mila");
