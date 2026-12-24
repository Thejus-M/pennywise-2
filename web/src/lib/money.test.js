// @ts-nocheck
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test } from 'vitest';
import * as M from './model/widget.js';

// The user asked for exact amounts: every screen shows the paise. A rounded amount can only
// come from a screen that rounds before it formats, so none may.
const files = (dir) => readdirSync(dir, { withFileTypes: true }).flatMap((f) => (f.isDirectory() ? files(join(dir, f.name)) : /\.(svelte|ts)$/.test(f.name) && !/\.test\./.test(f.name) ? [join(dir, f.name)] : []));

test('an amount always has its paise', () => {
	expect([8847, 0, 12.5, 1234567.891].map(M.formatGrouped)).toEqual(['8,847.00', '0.00', '12.50', '12,34,567.89']);
});
test('no screen rounds an amount to rupees', () => {
	const bad = files('src').filter((f) => /formatGrouped\(\s*(Math\.abs\()?Math\.(round|floor|ceil|trunc)|minimumFractionDigits: 0/.test(readFileSync(f, 'utf8')));
	expect(bad).toEqual([]);
});
