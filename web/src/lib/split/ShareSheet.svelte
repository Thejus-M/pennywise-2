<script lang="ts">
	// Share a split: everyone or one person, as text or an image (made in the browser).
	import { untrack } from 'svelte';
	import Sheet from './Sheet.svelte';
	import { personInitials, splitColor } from './maths';
	import { money, personPart, shareImage, shareText, type ShareModel } from './share';

	let { m, onclose, person = '' }: { m: ShareModel; onclose: () => void; person?: string } = $props();
	let who = $state(untrack(() => (person === 'You' ? '' : person)));
	let as = $state<'image' | 'text'>('image');
	let url = $state('');
	let blob: Blob | null = null;
	let note = $state('');
	const text = $derived(shareText(m, who || undefined));
	const file = $derived(`split-${m.merchant.replace(/[^a-z0-9]+/gi, '-').toLowerCase()}${who ? '-' + who.split(' ')[0].toLowerCase() : ''}.png`);

	$effect(() => {
		const w = who;
		let gone = false;
		shareImage(m, w || undefined).then((b) => {
			if (gone) return;
			blob = b;
			if (url) URL.revokeObjectURL(url);
			url = URL.createObjectURL(b);
		});
		return () => { gone = true; };
	});
	$effect(() => () => { if (url) URL.revokeObjectURL(url); });

	const flash = (s: string) => { note = s; setTimeout(() => (note = ''), 2500); };
	const canShare = typeof navigator !== 'undefined' && !!navigator.share;
	async function send() {
		try {
			if (as === 'image' && blob) {
				const f = new File([blob], file, { type: 'image/png' });
				if (navigator.canShare?.({ files: [f] })) return await navigator.share({ files: [f], text });
			}
			await navigator.share({ text });
		} catch (e) {
			if ((e as Error).name !== 'AbortError') flash('Could not open sharing. Copy it instead.');
		}
	}
	async function copy() {
		try {
			if (as === 'image' && blob) await navigator.clipboard.write([new ClipboardItem({ 'image/png': blob })]);
			else await navigator.clipboard.writeText(text);
			flash(as === 'image' ? 'Image copied' : 'Text copied');
		} catch {
			flash('This browser cannot copy that here. Download it instead.');
		}
	}
	function download() {
		const a = document.createElement('a');
		if (as === 'image') { a.href = url; a.download = file; }
		else { a.href = 'data:text/plain;charset=utf-8,' + encodeURIComponent(text); a.download = file.replace('.png', '.txt'); }
		a.click();
	}
	const ini = (n: string) => (n === 'You' ? 'Me' : personInitials(n));
</script>

<Sheet title="Share split" sub={who ? `${who}'s part · ${money(personPart(m, who).total)}` : `Everyone · ${money(m.paid)}`} {onclose}>
	<div class="who" role="group" aria-label="Whose part">
		<button class="w" class:on={!who} onclick={() => (who = '')}><span class="av all">All</span><span>Everyone</span></button>
		{#each m.people.filter((p) => !p.you) as p (p.name)}
			<button class="w" class:on={who === p.name} onclick={() => (who = p.name)} title={p.name}>
				<span class="av" style="--c:{splitColor(p.name, m.order)}">{ini(p.name)}</span><span>{p.name.split(' ')[0]}</span>
			</button>
		{/each}
	</div>
	<div class="seg" role="group" aria-label="Share as">
		<button class:on={as === 'image'} onclick={() => (as = 'image')}>Image</button>
		<button class:on={as === 'text'} onclick={() => (as = 'text')}>Text</button>
	</div>
	{#if as === 'image'}
		<div class="prev">{#if url}<img src={url} alt="The split, ready to share" />{:else}<span class="hint">Drawing…</span>{/if}</div>
	{:else}
		<pre class="txt">{text}</pre>
	{/if}
	{#if note}<p class="note" role="status">{note}</p>{/if}
	{#snippet foot()}
		<button class="btn" onclick={copy}>Copy</button>
		<button class="btn" onclick={download}>Save</button>
		<span class="grow"></span>
		{#if canShare}<button class="btn primary" onclick={send}>Share…</button>{/if}
	{/snippet}
</Sheet>

<style>
	.who { display: flex; gap: 4px; overflow-x: auto; margin: 0 -4px 10px; padding: 2px 4px 4px; scrollbar-width: none; }
	.w { flex: none; display: grid; justify-items: center; gap: 4px; width: 60px; padding: 6px 0; border: 0; border-radius: var(--r-md); background: none; color: var(--dim-1); font: inherit; font-size: 11px; cursor: pointer; touch-action: manipulation; }
	.w span:last-child { max-width: 56px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	.w.on { background: var(--row-selected); color: var(--fg); font-weight: 600; }
	.av { display: grid; place-items: center; width: 36px; height: 36px; border-radius: 50%; background: var(--c); color: #111; font-size: 11px; font-weight: 800; }
	.av.all { background: var(--chip-hover); color: var(--fg); }
	.w.on .av { box-shadow: 0 0 0 2px var(--raised), 0 0 0 4px var(--c, var(--accent)); }
	.seg { display: flex; padding: 2px; margin-bottom: 10px; border-radius: var(--r-md); background: var(--chip); }
	.seg button { flex: 1; height: 32px; border: 0; border-radius: var(--r-sm); background: none; color: var(--dim-1); font: inherit; font-size: 13px; font-weight: 600; cursor: pointer; }
	.seg button.on { background: var(--surface); color: var(--fg); }
	.prev { display: grid; place-items: center; min-height: 160px; border-radius: var(--r-lg); background: var(--sunken); overflow: hidden; }
	.prev img { display: block; width: 100%; height: auto; }
	.txt { margin: 0; padding: 12px 14px; border-radius: var(--r-lg); background: var(--sunken); font-family: var(--mono); font-size: 12px; line-height: 1.55; white-space: pre-wrap; }
	.hint { color: var(--dim-2); font-size: 12px; }
	.note { margin: 8px 0 0; color: var(--accent-text); font-size: 12px; }
	.btn { height: 40px; padding: 0 16px; border: 0; border-radius: var(--r-lg); background: var(--chip); color: var(--fg); font: inherit; font-size: 13px; font-weight: 700; cursor: pointer; touch-action: manipulation; }
	.btn:hover { background: var(--chip-hover); }
	.btn.primary { background: var(--accent-container); color: var(--accent-text); }
	.grow { flex: 1; }
	@media (max-width: 899px) { .btn { height: 44px; } }
</style>
