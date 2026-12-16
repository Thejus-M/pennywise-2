<script lang="ts">
	import { glide, buzz, hapticsOn } from '#lib/motion.ts';
	// Settings: look, banks (fetcher folder, login fields, install), about and
	// the hidden developer switch (7 taps on the version). ROADMAP §3–4.
	import { onMount } from 'svelte';
	import { store } from '#lib/store.svelte.ts';
	import { api } from '#lib/api.ts';
	import { getPref, setPref, setThemeAnimated } from '#lib/prefs.ts';
	import Header from '#lib/sections/Header.svelte';
	import Chip from '#lib/ui/Chip.svelte';
	import SecurityCard from '#lib/shell/SecurityCard.svelte';
	import BanksCard from '#lib/shell/BanksCard.svelte';

	let theme = $state(getPref('theme'));
	let size = $state(getPref('size'));
	let haptics = $state(hapticsOn() ? '1' : '0');
	const save = (k: string, v: string) => {
		try {
			localStorage.setItem(k, v);
		} catch {
			/* private mode */
		}
	};
	let about = $state<any>(null);

	// BC8: the calendar feed of due dates.
	let cal = $state<{ enabled: boolean; token: string | null; amounts: boolean } | null>(null);
	const calUrl = $derived(cal?.token ? `${location.origin}/api/v1/calendar.ics?token=${cal.token}` : '');
	async function setCal(body: Record<string, boolean>) {
		try {
			cal = await api.post('/calendar', body);
		} catch (e) {
			store.toast((e as Error).message, 'debit');
		}
	}
	async function copyCal() {
		try {
			await navigator.clipboard.writeText(calUrl);
			store.toast('Feed link copied. Add it in your calendar app as a subscription.', 'credit');
		} catch {
			store.toast('Could not copy. Select the link and copy it.', 'debit');
		}
	}

	onMount(async () => {
		api.get<any>('/calendar').then((c) => (cal = c)).catch(() => null);
		await store.loadBanks();
		about = await api.get('/about').catch(() => null);
	});

	// ---- developer gesture ---------------------------------------------------
	let taps = 0;
	let tapTimer: ReturnType<typeof setTimeout>;
	async function tapVersion() {
		clearTimeout(tapTimer);
		tapTimer = setTimeout(() => (taps = 0), 5000);
		taps++;
		if (store.developer) {
			if (taps >= 4) store.toast('Developer mode is already on');
			return;
		}
		if (taps >= 4 && taps < 7) store.toast(`${7 - taps} more tap${7 - taps === 1 ? '' : 's'}…`);
		if (taps === 7) {
			taps = 0;
			await setDeveloper(true);
			store.toast('Developer mode on', 'credit');
		}
	}
	async function setDeveloper(on: boolean, modules?: Record<string, boolean>) {
		try {
			const r = await api.post<any>('/developer', modules ? { modules } : { enabled: on });
			store.developer = r.developer;
			store.modules = r.modules ?? {};
			store.refresh(true);
		} catch (e) {
			store.toast((e as Error).message, 'debit');
		}
	}
	async function logout() {
		await api.post('/logout').catch(() => null);
		location.href = '/';
	}
</script>

<main class="page" class:wide={store.wide}>
	{#if !store.wide}<Header back />{/if}
	<h1>Settings</h1>
	<div class="cards">

	<section class="card stagger-in" style="--i: 0">
		<h2>Appearance</h2>
		<div class="line">
			<span class="k">Theme</span>
			<div class="wrap" use:glide={{ active: '.chip.active', bg: 'var(--chip-active)', radius: '999px' }}>
				{#each [['system', 'System'], ['dark', 'Dark'], ['light', 'Light']] as [v, l] (v)}
					<Chip active={theme === v} onclick={(e: MouseEvent) => { theme = v; setThemeAnimated(v, e); }}>{l}</Chip>
				{/each}
			</div>
		</div>
		<div class="line">
			<span class="k">Text size</span>
			<div class="wrap" use:glide={{ active: '.chip.active', bg: 'var(--chip-active)', radius: '999px' }}>
				{#each [['s', 'Small'], ['m', 'Normal'], ['l', 'Large']] as [v, l] (v)}
					<Chip active={size === v} onclick={() => { size = v; setPref('size', v); }}>{l}</Chip>
				{/each}
			</div>
		</div>
		<div class="line">
			<span class="k">Vibration on taps</span>
			<div class="wrap" use:glide={{ active: '.chip.active', bg: 'var(--chip-active)', radius: '999px' }}>
				{#each [['1', 'On'], ['0', 'Off']] as [v, l] (v)}
					<Chip active={haptics === v} onclick={() => { haptics = v; save('pw.haptics', v); if (v === '1') buzz('success'); }}>{l}</Chip>
				{/each}
			</div>
		</div>
		<div class="line">
			<span class="k">Bank is stale after</span>
			<div class="wrap" use:glide={{ active: '.chip.active', bg: 'var(--chip-active)', radius: '999px' }}>
				{#each [[24, '1 day'], [48, '2 days'], [96, '4 days'], [168, '1 week']] as [v, l] (v)}
					<Chip active={store.staleHours === v} onclick={() => store.setStaleHours(Number(v))}>{l}</Chip>
				{/each}
			</div>
		</div>
	</section>

	<BanksCard i={1} />

	<section class="card stagger-in" style="--i: 2">
		<h2>Payments saved twice</h2>
		<p class="cap dim1">A bank can word one payment two ways, so it was saved twice. This keeps one of each: the copy with your category, note, split or bill. Undo brings a copy back.</p>
		<span class="buttons"><button class="btn" onclick={() => store.fixCopies()}>Fix copies</button></span>
		{#each store.copiesLeft as p (p.a.id)}
			<div class="pair">
				<p class="cap dim1">Both copies have your edits. Keep one:</p>
				{#each [[p.a, p.b], [p.b, p.a]] as [me, other] (me.id)}
					<div class="copy">
						<div class="what">
							<b>{me.text}</b>
							<span class="cap dim1">{me.day} · ₹{(Math.abs(me.amount_minor) / 100).toLocaleString('en-IN')}{me.category ? ` · ${me.category}` : ''}{me.note ? ` · note: ${me.note}` : ''}{me.split ? ' · split' : ''}{me.bill ? ' · bill' : ''}</span>
						</div>
						<button class="btn" onclick={() => store.keepCopy(me.id, other.id)}>Keep this</button>
					</div>
				{/each}
			</div>
		{/each}
	</section>

	<section class="card stagger-in" style="--i: 2">
		<h2>Calendar feed</h2>
		<p class="cap dim1">Card due dates as a calendar your phone or desktop calendar can subscribe to, with a reminder the day before. A secret link guards it.</p>
		{#if cal}
			<div class="line">
				<span class="k">Feed</span>
				<div class="wrap" use:glide={{ active: '.chip.active', bg: 'var(--chip-active)', radius: '999px' }}>
					<Chip active={cal.enabled} onclick={() => setCal({ enabled: !cal!.enabled })}>{cal.enabled ? 'On' : 'Off'}</Chip>
				</div>
			</div>
			{#if cal.enabled}
				<div class="line">
					<span class="k">Amounts in events</span>
					<div class="wrap" use:glide={{ active: '.chip.active', bg: 'var(--chip-active)', radius: '999px' }}>
						<Chip active={cal.amounts} onclick={() => setCal({ amounts: !cal!.amounts })}>{cal.amounts ? 'Shown' : 'Hidden'}</Chip>
					</div>
				</div>
				<input class="feed" readonly value={calUrl} onfocus={(e) => (e.currentTarget as HTMLInputElement).select()} aria-label="Calendar feed link" />
				<div class="wrap" use:glide={{ active: '.chip.active', bg: 'var(--chip-active)', radius: '999px' }}>
					<button class="btn" onclick={copyCal}>Copy link</button>
					<a class="btn ghost" href={calUrl.replace(/^https?:/, 'webcal:')}>Open in calendar</a>
					<button class="btn quiet" onclick={() => confirm('Make a new link? Calendars that use the old link stop getting updates.') && setCal({ rotate: true })}>New link</button>
				</div>
				<p class="cap dim3">The calendar app must reach this PC (same Wi-Fi, or Tailscale) to refresh. It gets new dates while pennywise is unlocked; when locked, it keeps the last ones.</p>
			{/if}
		{/if}
	</section>

	<SecurityCard i={3} />

	{#if store.developer}
		<section class="card stagger-in" style="--i: 3">
			<h2>Developer</h2>
			<p class="cap dim1">Personal features for the owner's own setup. They stay hidden for everyone else.</p>
			<div class="line">
				<span class="k">Cashew sync</span>
				<Chip active={!!store.modules.cashew} onclick={() => setDeveloper(true, { cashew: !store.modules.cashew })}>
					{store.modules.cashew ? 'On' : 'Off'}
				</Chip>
			</div>
			<p class="cap dim3">The Cashew sync screens arrive in a later phase. Turning it on now keeps the Cashew fields in the data.</p>
			<button class="btn quiet" onclick={() => setDeveloper(false)}>Turn off developer mode</button>
		</section>
	{/if}

	<section class="card stagger-in" style="--i: 4">
		<h2>About</h2>
		<button class="version hit" onclick={tapVersion}>
			pennywise {about?.version ?? ''}{about?.schema ? ` · schema v${about.schema}` : ''}
		</button>
		{#if about?.dataFolder}<p class="cap dim2">Data folder: <code>{about.dataFolder}</code></p>{/if}
		<h3 class="sub-h">What leaves this PC</h3>
		<ul class="out cap">
			<li><b>Bank fetchers.</b> When you press Fetch, the fetcher opens your bank's own website ({store.banks.filter((b: any) => b.configured).map((b: any) => b.label).join(', ') || 'none set up'}) in a browser on this PC. Nothing else is sent to the bank.</li>
			<li><b>Receipt reader.</b> {about?.reader ? 'Reads photos with a model on this PC (127.0.0.1). The photos stay here.' : 'Not set up. When set up, it reads photos with a model on this PC.'}</li>
			{#if store.developer && store.modules.cashew}<li><b>Cashew sync (developer).</b> Opens the Cashew web app (cashewapp.web.app) in your browser, with the rows to add in the link.</li>{/if}
			<li><b>pennywise itself.</b> No telemetry, no update checks, no ads, no outside fonts. Your phone talks only to this PC.</li>
			{#if cal?.enabled}<li><b>Calendar feed.</b> Your calendar app fetches due dates from this PC{cal.amounts ? ', with amounts' : ', without amounts'}.</li>{/if}
		</ul>
		<button class="btn" onclick={logout}>Log out</button>
	</section>
	</div>
</main>

<style>
	.page {
		width: min(100%, 560px);
		margin: 0 auto;
		padding: 12px 12px 64px;
		display: grid;
		gap: 16px;
	}
	.page.wide {
		width: 100%;
		margin: 0 auto;
		max-width: var(--page-max);
		padding: 24px 28px 64px;
	}
	h1 {
		margin: 0;
		font-size: var(--t-xl);
	}
	.cards {
		display: grid;
		gap: 16px;
		align-items: start;
	}
	.page.wide .cards {
		grid-template-columns: minmax(0, 1.3fr) minmax(0, 1fr);
	}
	/* Banks fills the left column; Appearance, Developer and About stack
	   on the right. */
	.page.wide .cards > :global(section:nth-child(2)) {
		grid-column: 1;
		grid-row: 1 / span 4;
	}
	.page.wide .cards > :global(section:not(:nth-child(2))) {
		grid-column: 2;
	}
	section {
		display: grid;
		gap: 12px;
	}
	.cards :global(h2) {
		margin: 0;
		font-size: var(--t-md);
		font-weight: 700;
	}
	.cards :global(section > p) {
		margin: 0;
		font-size: 14px;
		color: var(--dim-2);
	}
	.cards :global(.line) {
		display: flex;
		align-items: center;
		gap: 12px;
		flex-wrap: wrap;
	}
	.cards :global(.k) {
		width: 90px;
		font-size: 14px;
		color: var(--dim-1);
	}
	.cards :global(.wrap) {
		display: flex;
		gap: 6px;
		flex-wrap: wrap;
	}
	code {
		font-family: var(--mono);
		font-size: 13px;
		color: var(--fg);
		overflow-wrap: anywhere;
	}
	.cards :global(.label) {
		font-size: 12px;
		font-weight: 700;
		letter-spacing: 0.04em;
		color: var(--dim-3);
	}
	.cards :global(input) {
		flex: 1;
		min-width: 0;
		height: 42px;
		padding: 0 14px;
		border-radius: var(--r-lg);
		background: var(--raised);
		border: 1px solid transparent;
		font-size: 14px;
	}
	.cards :global(input:focus) {
		border-color: var(--accent);
	}
	.cards :global(input::placeholder) {
		color: var(--dim-4);
	}
	.cards :global(.buttons) {
		display: flex;
		flex-wrap: wrap;
		gap: 8px;
	}
	.cards :global(.btn) {
		min-height: 40px;
		padding: 0 16px;
		border-radius: var(--r-lg);
		font-size: 14px;
		font-weight: 700;
		background: var(--chip);
		white-space: nowrap;
		justify-self: start;
	}
	.cards :global(.btn:hover:not(:disabled)) {
		background: var(--chip-hover);
	}
	.cards :global(.btn:disabled) {
		opacity: 0.45;
	}
	.cards :global(.btn.primary) {
		color: var(--accent-text);
		background: var(--accent-container);
	}
	.cards :global(.btn.quiet) {
		background: none;
		color: var(--dim-1);
	}
	.version {
		justify-self: start;
		font-size: 14px;
		color: var(--dim-1);
		user-select: none;
		-webkit-user-select: none;
	}
	.cards :global(.feed) {
		width: 100%;
		min-height: 40px;
		padding: 0 12px;
		border-radius: var(--r-md);
		background: var(--raised);
		border: 1px solid var(--sep);
		font-family: var(--mono);
		font-size: 12px;
		margin: 8px 0;
	}
	.sub-h {
		margin: 16px 0 6px;
		font-size: 13px;
	}
	.out {
		margin: 0 0 12px;
		padding-left: 18px;
		display: grid;
		gap: 6px;
	}
	.pair {
		margin-top: 12px;
		padding-top: 10px;
		border-top: 1px solid var(--line, #333);
	}
	.copy {
		display: flex;
		gap: 10px;
		align-items: center;
		justify-content: space-between;
		padding: 6px 0;
	}
	.copy .what {
		display: grid;
		gap: 2px;
		min-width: 0;
		color: inherit;
		text-decoration: none;
	}
</style>
