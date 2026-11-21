// 真引擎冒烟测试：加载 mos_ripple.wasm → 建合成 → 在预合成层上应用 mos.ripple → 出 3 张图。
//   effectcraft-cli script tools/engine_check.jsx
// 用预合成层而不是文字层：涟漪需要一整张不透明画面才能看清环面。
var PLUGIN = "D:\\mossls\\mos\\形变\\mos_液态\\mos_涟漪\\dist\\zh-zh\\mos_ripple.wasm";
var OUT = "D:\\mossls\\mos\\形变\\mos_液态\\mos_涟漪\\tests\\out\\engine";
var EFFECT = "mos.ripple";
app.run("effect.plugins.load", { path: PLUGIN });

var inner = app.project.items.addComp("ripple_plate", 960, 540, 1, 1 / 30, 30);
inner.layers.addSolid([0.05, 0.11, 0.25], "bg", 960, 540, 1);
var card = inner.layers.addSolid([0.85, 0.42, 0.12], "card", 380, 240, 1);
card.property("ADBE Transform Group").property("ADBE Position").setValue([300, 210]);
var title = inner.layers.addText("MOS RIPPLE");
title.property("ADBE Transform Group").property("ADBE Position").setValue([480, 320]);
var td = title.property("ADBE Text Properties").property("ADBE Text Document");
var doc = td.value;
doc.fontSize = 92;
doc.fillColor = [1, 0.95, 0.85];
td.setValue(doc);

var c = app.project.items.addComp("ripple_test", 960, 540, 1, 1 / 30, 30);
c.openInViewer();
var plate = c.layers.add(inner);
plate.property("ADBE Transform Group").property("ADBE Position").setValue([480, 270]);

var res = app.run("effect.apply", { layer: plate.id, effect: EFFECT });
writeLn("apply -> " + JSON.stringify(res && res.params ? res.params : res));

var shots = [
  ["01-default", 0, {}],
  ["02-feather-95", 0, { feather: 95, highlight: 70 }],
  ["03-edgefade-0", 0, { edge_fade: 0, amount: 150, size: 70 }],
];
for (var i = 0; i < shots.length; i++) {
  var p = shots[i][2];
  for (var k in p) {
    if (Object.prototype.hasOwnProperty.call(p, k)) {
      app.run("prop.set", { layer: plate.id, path: "effects/#1/" + k, value: p[k] });
    }
  }
  app.run("time.set", { time: shots[i][1] });
  var r = app.run("render.saveCurrentPreview", { comp: c.id, path: OUT + "\\" + shots[i][0] + ".png" });
  writeLn(shots[i][0] + " -> " + JSON.stringify(r && r.path ? r.path : r));
}
"done";
