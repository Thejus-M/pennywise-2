<script lang="ts">
	// How the theme changes. A tap chooses an effect and plays it on a small page. The preview plays
	// the same code as the real change (theme-effects.ts) and never touches the theme itself.
	import Button from '#lib/ui/Button.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import { reduced } from '#lib/motion.ts';
	import { getEffect, isDark, setEffect } from '#lib/prefs.ts';
	import { EFFECTS, OLD_ON_TOP, playEffect, type EffectId } from '#lib/theme-effects.ts';

	let seen = $state<EffectId>(getEffect());
	/** The look that the small page shows now. */
	let dark = $state(isDark());
	let playing = $state(false);
	let stage = $state<HTMLElement>();
	let a = $state<HTMLElement>();
	let b = $state<HTMLElement>();
	let fx = $state<HTMLElement>();
	const still = reduced();
	const about = $derived(EFFECTS.find((e) => e.id === seen)!);
	let run = 0;

	async function play(id: EffectId) {
		seen = id;
		if (!stage || !a || !b || !fx) return;
		const mine = ++run;
		for (const el of [a, b, fx]) for (const m of el.getAnimations({ subtree: true })) m.cancel();
		fx.replaceChildren();
		if (id === 'none' || still) {
			playing = false; // it can stop another effect half way
			b.style.visibility = 'hidden';
			dark = !dark;
			return;
		}
		playing = true;
		const [w, h] = [stage.clientWidth, stage.clientHeight];
		const top = OLD_ON_TOP.has(id);
		a.style.zIndex = top ? '1' : '0';
		b.style.zIndex = top ? '0' : '1';
		b.style.visibility = 'visible';
		const layer = { old: a, new: b };
		const last = playEffect(id, { w, h, x: w - 21, y: 19, dark: !dark, fx, move: (l, frames, ms) => layer[l].animate(frames, { duration: ms, fill: 'forwards' }) });
		await last.finished.catch(() => undefined);
		if (mine !== run || !a || !b || !fx) return; // played again, or the page is left
		// The small page is the new look now: the next one goes back.
		dark = !dark;
		b.style.visibility = 'hidden';
		for (const el of [a, b]) for (const m of el.getAnimations()) m.cancel();
		fx.replaceChildren();
		playing = false;
	}
	function use(id: EffectId) {
		setEffect(id);
		void play(id);
	}
</script>

{#snippet page(night: boolean)}
	<i class="bar"><u></u><s></s></i>
	<i class="big"><b></b></i>
	{#each [62, 48, 70] as w, i (i)}<i class="line"><u></u><span style="width:{w}%"></span><em></em></i>{/each}
	<span class="gone">{night ? 'Dark' : 'Light'}</span>
{/snippet}

<details class="effects" id="theme-effect">
	<summary><span class="head"><b>Theme effect</b><small>How the page changes with the sun or the moon</small></span><span class="now">{about.label}</span></summary>
	<div class="try">
		<div class="stage" bind:this={stage} aria-hidden="true">
			<div class="look" class:night={dark} bind:this={a}>{@render page(dark)}</div>
			<div class="look over" class:night={!dark} bind:this={b}>{@render page(!dark)}</div>
			<div class="fx" bind:this={fx}></div>
		</div>
		<div class="side">
			<div class="names" role="group" aria-label="Theme effect">
				{#each EFFECTS as e (e.id)}
					<button type="button" class:on={seen === e.id} aria-pressed={seen === e.id} onclick={() => use(e.id)}>{#if seen === e.id}<Icon name="check" size={14} />{/if}{e.label}</button>
				{/each}
			</div>
			<p role="status">{still && seen !== 'none' ? 'This device asks for less motion, so the theme changes with no effect.' : about.say}</p>
			<div class="acts">
				<Button onclick={() => play(seen)} disabled={playing}>Play again</Button>
			</div>
		</div>
	</div>
</details>

<style>
	summary { display: flex; align-items: center; gap: 12px; min-height: 52px; cursor: pointer; list-style: none; }
	summary::-webkit-details-marker { display: none; }
	summary::after { content: ''; flex: none; width: 7px; height: 7px; margin: -4px 4px 0 0; border: solid var(--dim-2); border-width: 0 2px 2px 0; rotate: 45deg; }
	details[open] > summary::after { rotate: 225deg; margin-top: 4px; }
	.now { font-size: 13px; color: var(--dim-2); }
	details[open] .now { display: none; }
	.try { padding-top: 12px; }
	.head { flex: 1; min-width: 0; display: grid; gap: 2px; }
	.head b { font-size: 14px; font-weight: 600; }
	.head small { font-size: 13px; color: var(--dim-2); }
	.try { display: grid; grid-template-columns: 148px minmax(0, 1fr); gap: 16px; align-items: start; }
	.stage { position: relative; height: 236px; overflow: hidden; border-radius: 18px; box-shadow: 0 0 0 1px var(--hairline); isolation: isolate; }
	.look { --p: #f4f3ee; --c: #fff; --t: #1b1c1f; --l: #cfcdc4; position: absolute; inset: 0; display: grid; grid-template-rows: 22px 58px repeat(3, 30px); gap: 9px; padding: 9px 10px; background: var(--p); }
	.look.night { --p: #0f1012; --c: #1b1c20; --t: #f1f1f1; --l: #3c3e45; }
	.over { visibility: hidden; }
	.look i { display: flex; align-items: center; gap: 7px; }
	.bar { justify-content: space-between; }
	.bar u { width: 46px; height: 7px; border-radius: 4px; background: var(--t); }
	.bar s { width: 12px; height: 12px; border-radius: 50%; border: 2px solid var(--accent); }
	.big { border-radius: 11px; background: var(--c); }
	.big b { width: 62px; height: 11px; margin-left: 11px; border-radius: 5px; background: var(--t); }
	.line { padding: 0 8px; border-radius: 9px; background: var(--c); }
	.line u { width: 13px; height: 13px; border-radius: 50%; background: var(--accent); opacity: 0.75; }
	.line span { height: 6px; border-radius: 3px; background: var(--l); }
	.line em { width: 20px; height: 6px; margin-left: auto; border-radius: 3px; background: var(--debit); }
	.fx { position: absolute; inset: 0; z-index: 2; overflow: hidden; }
	.side { display: grid; gap: 12px; min-width: 0; }
	.names { display: flex; flex-wrap: wrap; gap: 6px; }
	.names button { display: inline-flex; align-items: center; gap: 5px; min-height: 40px; padding: 0 12px; border: 0; border-radius: var(--r-pill); background: var(--chip); color: var(--fg); font: inherit; font-size: 13px; font-weight: 600; cursor: pointer; }
	@media (hover: hover) { .names button:hover { background: var(--chip-hover); } }
	.names button.on { background: var(--accent-container); color: var(--accent-text); }
	p { margin: 0; min-height: 2.7em; font-size: 14px; line-height: 1.35; color: var(--dim-1); }
	.acts { display: flex; flex-wrap: wrap; gap: 8px; }
	.gone { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
	@media (max-width: 479px) {
		.try { grid-template-columns: minmax(0, 1fr); }
		.stage { width: 148px; justify-self: center; }
		p { min-height: 0; }
	}
</style>
