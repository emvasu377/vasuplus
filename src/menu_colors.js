// VASU+: палитра «квадратики» и перетаскивание окна. Вставляется внутрь hudpp_menu.
  // цвета 0..50 это прежняя полоса, с 51: 12 тонов по 4 яркости по 6 насыщенностей (то же считает color_of в engine.rs)
  function colOf(v) {
    if (v <= 50) return barColor(v / 50);
    var i = v - 51, h = Math.floor(i / 24) * 30, sat = (i % 6) / 5, val = [1, 0.75, 0.55, 0.35][Math.floor(i % 24 / 6)];
    return hex([5, 3, 1].map(function (n) { var k = (n + h / 60) % 6; return 255 * (val - val * sat * Math.max(0, Math.min(k, 4 - k, 1))); }));
  }

  // палитра как в QoL Lock: все цвета сразу, квадратиками в два ряда; список приходит из engine.rs
  function vasuSwatches(parent, key, title, list) {
    var row = make("Panel", parent, "", "VasuSwatches"), chips = [];
    label(row, "HudppRowTitle VasuSwatchTitle", title);
    var grid = make("Panel", row, "", "VasuGrid"), line;
    list.forEach(function (v, i) {
      if (i % 15 === 0) line = make("Panel", grid, "", "VasuLine");
      var b = button(line, "VasuChip", function () { set(key, v); });
      var color = quiet(make("Panel", b, "", "VasuChipColor"));
      // первый квадратик «как было»: цвет наполовину с тёмным
      color.style.backgroundColor = v < 0 ? "gradient( linear, 0% 0%, 100% 100%, from( " + APPCOL[key] + " ), color-stop( 0.5, " + APPCOL[key] + " ), color-stop( 0.52, #20242a ), to( #20242a ) )" : colOf(v);
      b.SetPanelEvent("onmouseover", function () { peekAt(key, v); });
      b.SetPanelEvent("onmouseout", function () { unpeek(key, v); });
      chips.push([v, b]);
    });
    ui[key] = { sync: function () {
      // цвет из старой полосы, которого нет среди квадратиков: обводим самый похожий
      var v = s[key], near = v;
      if (v >= 0 && list.indexOf(v) < 0) {
        var rgb = function (n) { var h = colOf(n); return [1, 3, 5].map(function (i) { return parseInt(h.substr(i, 2), 16); }); };
        var mine = rgb(v), best = 1e9;
        list.forEach(function (n) {
          if (n < 0) return;
          var d = rgb(n).reduce(function (sum, x, i) { return sum + (x - mine[i]) * (x - mine[i]); }, 0);
          if (d < best) { best = d; near = n; }
        });
      }
      chips.forEach(function (c) { cls(c[1], "VasuSel", c[0] === near); });
    } };
    return row;
  }

  // окно тащится за шапку: вместо курсора (его позицию игра скрипту не даёт) тянется пустая рамка, куда бросили, туда и окно
  function vasuDrag(head) {
    head.SetDraggable(true);
    $.RegisterEventHandler("DragStart", head, function (id, drag) {
      var k = panel.actualuiscale_x || 1, w = panel.actuallayoutwidth / k;
      var ghost = make("Panel", menu, "", "VasuGhost");
      ghost.style.width = Math.round(w) + "px";
      ghost.style.height = Math.round(panel.actuallayoutheight / k) + "px";
      drag.displayPanel = ghost;
      drag.offsetX = Math.round(w / 2);
      drag.offsetY = 30;
      drag.removePositionBeforeDrop = false;
      return true;
    });
    $.RegisterEventHandler("DragEnd", head, function (id, ghost) {
      var k = ghost.actualuiscale_x || 1, x = ghost.actualxoffset / k, y = ghost.actualyoffset / k;
      var w = (menu.actuallayoutwidth - panel.actuallayoutwidth) / k, h = menu.actuallayoutheight / k - 200;
      var fit = function (n, max) { return Math.round(Math.max(0, max > 0 ? Math.min(n, max) : n)); };
      if (isFinite(x) && isFinite(y)) panel.style.margin = fit(y, h) + "px 0px 0px " + fit(x, w) + "px";
      ghost.DeleteAsync(0);
      return true;
    });
  }

