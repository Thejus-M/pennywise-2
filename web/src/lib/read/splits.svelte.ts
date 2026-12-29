// The splits that the user made on this device, on photos that the server did not read yet. They are kept
// encrypted on this device, go with the photo when it gets the server's id, and go over to the bill when
// its full reading has the same items. Else they wait here until the user looks at them.
import * as device from '#lib/device.ts';
import type { Held } from './carry.ts';

class Splits {
	at = $state<Record<string, Held>>({});
	/** Where a photo is now that the server has it: an open split page goes on with the new id. */
	moved = $state<Record<string, string>>({});
	async read() {
		const all: Record<string, Held> = {};
		for (const id of await device.splitIds()) {
			try {
				const h = JSON.parse((await device.getSplit(id)) ?? 'null');
				if (h?.draft?.people && h.lines) all[id] = h;
			} catch {
				/* not readable: it is as if it was not there */
			}
		}
		this.at = all;
	}
	async save(id: string, h: Held): Promise<boolean> {
		const ok = await device.setSplit(id, JSON.stringify(h));
		if (ok) this.at = { ...this.at, [id]: h };
		return ok;
	}
	async move(from: string, to: string) {
		if (from === to) return;
		this.moved = { ...this.moved, [from]: to };
		const text = await device.getSplit(from);
		if (!text || !(await device.setSplit(to, text))) return;
		await this.drop(from);
		await this.read();
	}
	async drop(id: string) {
		await device.dropSplit(id);
		const { [id]: _gone, ...rest } = this.at;
		this.at = rest;
	}
	/** Another user can come next. */
	clear() {
		this.at = {};
		this.moved = {};
	}
}
export const splits = new Splits();
