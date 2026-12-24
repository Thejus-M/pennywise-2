// Installing the site as an app. Chrome, Brave and Edge offer it with an event; other browsers
// only have a menu entry, so the card tells where it is.
type Prompt = Event & { prompt(): Promise<void>; userChoice: Promise<{ outcome: string }> };

class Install {
	private event = $state.raw<Prompt | null>(null);
	/** This page runs as the installed app. */
	inApp = $state(false);
	/** It was installed from this page just now. */
	done = $state(false);
	/** The browser can install it with one tap. */
	ready = $derived(!!this.event && !this.inApp);

	/** Call once, as early as possible: the browser sends the event right after the page loads. */
	listen() {
		const app = window.matchMedia('(display-mode: standalone), (display-mode: window-controls-overlay), (display-mode: minimal-ui)');
		this.inApp = app.matches || (navigator as { standalone?: boolean }).standalone === true;
		app.addEventListener('change', (e) => (this.inApp = e.matches));
		window.addEventListener('beforeinstallprompt', (e) => {
			e.preventDefault();
			this.event = e as Prompt;
		});
		window.addEventListener('appinstalled', () => {
			this.event = null;
			this.done = true;
		});
	}
	async ask() {
		const e = this.event;
		if (!e) return;
		await e.prompt();
		await e.userChoice;
		this.event = null; // one event asks once; the browser sends a new one when it may ask again
	}
}
export const install = new Install();

export type Way = 'safe' | 'ios' | 'firefox-phone' | 'firefox' | 'menu';
/** How to install when the browser offers no button. */
export function wayFor(ua: string, secure: boolean, touchMac = false): Way {
	if (!secure) return 'safe';
	if (/iPhone|iPad|iPod/.test(ua) || (/Macintosh/.test(ua) && touchMac)) return 'ios';
	if (/Firefox\//.test(ua)) return /Android/.test(ua) ? 'firefox-phone' : 'firefox';
	return 'menu';
}
