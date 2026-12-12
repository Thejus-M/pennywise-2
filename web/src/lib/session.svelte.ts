import { api, setCsrf } from './api.ts';

export type User = { username: string; role: 'admin' | 'user'; totp: boolean };

export const app = $state({
	ready: false,
	user: null as User | null,
	locked: false
});

/** Load the session from the server (cookie). */
export async function refresh() {
	try {
		const s = await api('/auth/session', { quiet: true });
		setCsrf(s.csrf);
		app.user = { username: s.username, role: s.role, totp: s.totp };
		app.locked = !s.unlocked;
	} catch {
		app.user = null;
		app.locked = false;
	} finally {
		app.ready = true;
	}
}

export function signedOut() {
	app.user = null;
	app.locked = false;
	setCsrf('');
}
