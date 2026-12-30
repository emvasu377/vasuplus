// node --test tools/test_level_jar.cjs
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');
const source = fs.readFileSync(__dirname + '/../src/engine/customlock.js', 'utf8');
const functions = source.slice(source.indexOf('function rgb('), source.indexOf('function lighter('))
    + source.slice(source.indexOf('function jarTint('), source.indexOf('function colours(s)'));

test('tint the native level fill without drawing over the frame or changing XP geometry', () => {
    const frame = {id:'SoulsFrame'}, fill = {id:'SoulsFill'}, number = {id:'PlayerLevelNumber'};
    let panels = [frame, fill, number], updates = 0, last;
    const context = {
        HUD_P: {}, paintChildren: () => panels, ok: Boolean,
        styleList(group, styles) { assert.equal(group, 'vasuLevelJar'); last = styles; updates++; }
    };
    vm.runInNewContext(functions, context);
    const style = (panel, name) => last.find(([p, k]) => p === panel && k === name)?.[2];
    for (const color of ['#ff8bab', '#78ffc9', '#f021b3', '#000000', '#ffffff', '#00ff00', '#0000ff']) {
        context.levelJar(color);
        const before = updates;
        context.levelJar(color);
        assert.equal(updates, before);
        assert.equal(style(frame, 'washColor'), color);
        for (const [panel, key] of last) {
            assert.ok(panel === fill || panel === frame);
            assert.ok(['brightness','washColor','opacity'].includes(key));
        }
        const channel = (hex, i) => parseInt(hex.slice(1 + 2*i, 3 + 2*i), 16);
        [120,255,201].forEach((base,i) => {
            const v = base / 255 * channel(style(fill,'washColor'), i) * Number(style(fill,'brightness'));
            assert.ok(Math.abs(v - channel(color,i)) < 1.2);
        });
    }
    const replacement = {id:'SoulsFill'};
    panels = [frame, replacement];
    context.levelJar('#0000ff');
    assert.ok(style(replacement,'washColor'));
    assert.equal(style(fill,'washColor'), undefined);
    context.levelJar('');
    assert.equal(last.length, 0);
});
