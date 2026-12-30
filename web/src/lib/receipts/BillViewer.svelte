<script lang="ts">
	import ShareSheet from '#lib/split/ShareSheet.svelte';
	import * as S from '#lib/split/state.ts';
	import { splits } from '#lib/read/splits.svelte.ts';
	import { shareModel } from '#lib/split/share.ts';
	import { photoInfoUrl } from '#lib/p2/bridge.ts';
	import { openTransaction } from '#lib/open.ts';
	import Segment from '#lib/ui/Segment.svelte';
	import Button from '#lib/ui/Button.svelte';
	// One bill, over the whole screen. Laptop and tablet: the photo on the left (zoom, turn,
	// resize, fold) and the text bill on the right. Phone: the bill first, the
	// photo one tap away, the main tools at the bottom. Arrow keys or a sideways
	// swipe go through the list it was opened from; on a laptop it also shrinks
	// to a card in the corner while you look at something else.
	import { onMount, tick, untrack } from 'svelte';
	import { innerWidth as winW } from 'svelte/reactivity/window';
	import { goto } from '$app/navigation';
	import { store, M } from '#lib/store.svelte.ts';
	import { rise, collapse } from '#lib/motion.ts';
	import Icon from '#lib/ui/Icon.svelte';
	import IconBtn from '#lib/ui/IconBtn.svelte';
	import CatAvatar from '#lib/ui/CatAvatar.svelte';
	import CategoryPicker from '#lib/sections/CategoryPicker.svelte';
	import LinkPicker from './LinkPicker.svelte';
	import DeliveryLine from './DeliveryLine.svelte';
	import JoinPicker from './JoinPicker.svelte';
	import { deliveryOf } from './delivery.ts';
	import FuelBack from '#lib/vehicles/FuelBack.svelte';
	import LinkedPayment from './LinkedPayment.svelte';
	import BillBoard from './BillBoard.svelte';
	import KindBody from './KindBody.svelte';
	import KindChip from './KindChip.svelte';
	import { kindOf, kindTitle, needsLink } from './kinds.ts';
	import Menu, { type MenuItem } from '#lib/ui/Menu.svelte';
	import PhotoPane from './PhotoPane.svelte';
	import PhotoFacts from './PhotoFacts.svelte';
	import type { PhotoInfo } from './photo-info.ts';
	import { checkLine, slipLines } from './bill-lines.ts';
	import { billCategory, stateMark, sumsHold } from './bill-list.ts';

	const receipt = $derived<any>(store.receipts.find((r: any) => r.id === store.viewerId));
	const txn = $derived(receipt?.transactionId ? (store.transactions.find((t: any) => t.id === receipt.transactionId) ?? null) : null);
	const guess = $derived(!txn && receipt?.suggestedTxn ? store.transactions.find((t: any) => t.id === receipt.suggestedTxn) : null);
	const items = $derived<any[]>(receipt?.items ?? []);
	const hasPhoto = $derived(!!receipt && (!!receipt.storedPath || !!receipt.imageSaved));
	/** Every photo of the bill: its own, then its joined pages. */
	const photos = $derived<string[]>(receipt ? [receipt.id, ...(receipt.pages ?? []).map((p: any) => p.id)] : []);
	let shot = $state(0);
	const photo = $derived(photos[Math.min(shot, photos.length - 1)] ?? '');
	const readingPage = $derived(!!receipt?.pages?.some((p: any) => p.state === 'reading'));
	const badPage = $derived((receipt?.pages ?? []).findIndex((p: any) => p.state === 'failed') + 2);
	const delivery = $derived(receipt ? deliveryOf(store.deliveries, { txnId: receipt.transactionId, billId: receipt.id }) : null);
	const kind = $derived(kindOf(receipt));
	const mark = $derived(receipt ? stateMark(receipt) : null);
	const cat = $derived(receipt ? billCategory(receipt, txn) : null);
	/** Other photos of the same payment: a UPI screen or a dashboard beside the bill. */
	const others = $derived<any[]>(receipt?.transactionId ? (store.receiptsByTxn[receipt.transactionId] ?? []).filter((r: any) => r.id !== receipt.id) : []);
	const waiting = $derived(receipt?.state === 'unmatched' && !receipt?.scanning);
	/** The screen of a UPI app has no items: its whole amount is split, on the page of the payment. */
	const wholeOnly = $derived(kind.id === 'upi' && !items.length && Number(receipt?.total ?? txn?.amount) !== 0);
	const canSplit = $derived(!!kind.split && (items.length > 0 || wholeOnly) && (txn ? txn.amount < 0 : waiting));
	const title = $derived((receipt && kindTitle(receipt)) || (txn ? M.transactionDisplayName(txn, store.merchantNames) : '') || (receipt?.readState === 'failed' ? 'Unread bill' : 'Bill'));
	const rs = (n: number | null | undefined) => (n == null ? '–' : '₹' + M.formatGrouped(Math.abs(Number(n))));
	// Side by side already on a tablet or a phone held sideways, where the rest of the app is still the phone one.
	const wide = $derived(store.wide || (winW.current ?? 0) >= 700);
	const min = $derived(store.viewerMin);
	/** The pencil: every value can be added, and lines come and go. */
	const canArrange = $derived(!!receipt);

	// ---- the bills to step through ----
	const ids = $derived.by(() => {
		const have = new Set(store.receipts.map((r: any) => r.id));
		const list = store.viewerList.filter((id) => have.has(id));
		return list.includes(store.viewerId ?? '') ? list : store.receipts.map((r: any) => r.id);
	});
	const at = $derived(ids.indexOf(store.viewerId ?? ''));
	let side = $state(1);
	function step(by: number) {
		const next = ids[at + by];
		if (!next) return;
		sure(() => {
			side = by;
			store.viewerId = next;
		});
	}

	// ---- layout: saved on this device ----
	const KEY = 'pw.billviewer';
	const saved = (() => {
		try {
			return JSON.parse(localStorage.getItem(KEY) ?? '{}');
		} catch {
			return {};
		}
	})();
	let paneW = $state<number>(Math.min(1100, Math.max(280, Number(saved.w) || 520)));
	let folded = $state<'' | 'photo' | 'bill'>(saved.folded === true ? 'photo' : saved.folded === 'bill' ? 'bill' : saved.folded === 'photo' ? 'photo' : '');
	/** Phone: the bill, its photo, or the photo above the bill to compare them. */
	let tab = $state<'bill' | 'both' | 'photo'>(saved.both ? 'both' : 'bill');
	/** The photo's part of the height when both show. */
	let share = $state<number>(Math.min(0.75, Math.max(0.2, Number(saved.share) || 0.45)));
	const showBill = () => { if (tab === 'photo') tab = 'bill'; };
	$effect(() => {
		localStorage.setItem(KEY, JSON.stringify({ w: Math.round(paneW), folded, both: tab === 'both' || bothAfter, share }));
	});
	const widest = () => Math.max(300, innerWidth - 460);
	function drag(e: PointerEvent) {
		const el = e.currentTarget as HTMLElement;
		el.setPointerCapture(e.pointerId);
		const x0 = e.clientX;
		const w0 = Math.min(paneW, widest());
		const move = (m: PointerEvent) => (paneW = Math.min(Math.max(280, w0 + m.clientX - x0), widest()));
		const up = () => {
			el.removeEventListener('pointermove', move);
			el.removeEventListener('pointerup', up);
			el.removeEventListener('pointercancel', up);
		};
		el.addEventListener('pointermove', move);
		el.addEventListener('pointerup', up);
		el.addEventListener('pointercancel', up);
	}
	/** Phone, both: the line between them goes up and down. */
	function dragDown(e: PointerEvent) {
		const el = e.currentTarget as HTMLElement;
		const room = el.parentElement!.getBoundingClientRect();
		el.setPointerCapture(e.pointerId);
		const move = (m: PointerEvent) => (share = Math.min(0.75, Math.max(0.2, (m.clientY - room.top) / room.height)));
		const up = () => {
			el.removeEventListener('pointermove', move);
			el.removeEventListener('pointerup', up);
			el.removeEventListener('pointercancel', up);
		};
		el.addEventListener('pointermove', move);
		el.addEventListener('pointerup', up);
		el.addEventListener('pointercancel', up);
	}
	function shareKey(e: KeyboardEvent) {
		if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') e.stopPropagation(); // not the next bill
		if (e.key !== 'ArrowUp' && e.key !== 'ArrowDown') return;
		e.preventDefault();
		share = Math.min(0.75, Math.max(0.2, share + (e.key === 'ArrowUp' ? -0.05 : 0.05)));
	}
	function gripKey(e: KeyboardEvent) {
		if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return;
		e.preventDefault();
		e.stopPropagation();
		paneW = Math.min(Math.max(280, paneW + (e.key === 'ArrowLeft' ? -40 : 40)), widest());
	}

	const first = (el: HTMLElement) => {
		el.focus();
		el.scrollIntoView({ block: 'nearest' });
	};

	// ---- tools ----
	let linking = $state(false);
	let joining = $state(false);
	let fileEl = $state<HTMLInputElement>();
	let arrange = $state(false);
	let splitting = $state(false);
	/** The split has picks that are not saved. Whatever would lose them asks first. */
	let unsaved = $state(false);
	let held = $state.raw<(() => void) | null>(null);
	function sure(go: () => void) {
		if (splitting && unsaved) held = go;
		else go();
	}
	function throwAway() {
		const go = held;
		held = null;
		unsaved = false;
		splitting = false;
		go?.();
	}
	let picking = $state(false);
	let active = $state<string | null>(null);
	let info = $state.raw<PhotoInfo | null | false>(null);
	let showInfo = $state(false);
	let body = $state<HTMLElement>();
	let stepped = false;
	$effect(() => {
		void store.viewerId;
		untrack(() => {
			held = null;
			linking = joining = splitting = picking = showInfo = false;
			arrange = receipt?.readState === 'failed'; // nothing was read: it is typed by hand
			shot = 0;
			active = null;
			info = null;
			// A window that just opened is at the top already; asking costs a layout.
			if (stepped) body?.scrollTo(0, 0);
			stepped = true;
		});
	});
	async function toggleInfo() {
		showInfo = !showInfo;
		const id = photo;
		if (showInfo && !info) {
			const got = await fetch(photoInfoUrl(id), { credentials: 'same-origin' }).then((r) => (r.ok ? r.json() : null)).catch(() => null);
			if (photo === id) info = got ?? false;
		}
	}
	function showPhoto(i: number) {
		shot = i;
		info = null;
		if (showInfo) {
			showInfo = false;
			void toggleInfo();
		}
	}
	/** The pickers open at the top of the bill, with all the room; "Both" comes back when they close. */
	let bothAfter = false;
	$effect(() => {
		if (linking || joining) return;
		untrack(() => {
			if (bothAfter && tab === 'bill') tab = 'both';
			bothAfter = false;
		});
	});
	function toTop() {
		if (tab === 'both') [tab, bothAfter] = ['bill', true];
		showBill();
		if (folded === 'bill') folded = '';
		body?.scrollTo({ top: 0, behavior: 'smooth' });
	}
	function toggleLink() {
		linking = !linking;
		joining = false;
		if (linking) toTop();
	}
	function startJoin() {
		joining = true;
		linking = false;
		toTop();
	}
	async function addShot(files: FileList | null) {
		const f = files?.[0];
		if (fileEl && f) await store.addPage(receipt.id, f);
		if (fileEl) fileEl.value = '';
	}
	/** The page a "Separate" is about: the one shown, or the only one there is. */
	const loose = $derived(photos.length > 1 ? (photo !== receipt?.id ? photo : photos.length === 2 ? photos[1] : '') : '');
	function toggleSplit() {
		sure(() => {
			if (wholeOnly) return leave(txn ? `/split/${txn.id}` : `/split/photo/${receipt.id}`);
			splitting = !splitting;
			arrange = false;
			showBill();
		});
	}
	function toggleArrange() {
		sure(() => {
			arrange = !arrange;
			splitting = false;
			showBill();
		});
	}
	function recalc() {
		const changed = store.editBill(receipt.id, [{ op: 'recalc' }], 'Worked out again.');
		if (changed) return;
		const s = slipLines(receipt);
		store.toast(sumsHold(receipt) ? 'Checked: the bill adds up.' : checkLine(s).text + '.', sumsHold(receipt) ? 'credit' : 'debit', undefined, 'bill');
	}
	/** The two ways to ask the reader again. */
	const again = $derived<MenuItem[]>(
		!receipt
			? []
			: [
					...(items.length && kind.category ? [{ icon: 'tag' as const, label: 'Find the categories again', run: () => void store.findCategories(receipt.id) }] : []),
					...(hasPhoto ? [{ icon: 'image' as const, label: 'Read the photo again', ask: 'Hold: your edits are replaced', run: () => void store.rereadReceipt(receipt.id) }] : [])
				]
	);
	const finding = $derived(!!receipt && store.finding.includes(receipt.id));
	const noCats = $derived(!!receipt && !!kind.category && items.length > 0 && !cat?.category && !items.some((i: any) => i.category || receipt.assign?.[i.line]?.category));
	const more = $derived<MenuItem[]>(
		!receipt
			? []
			: [
					...(wide || !kind.paper ? [] : [{ icon: 'calculator' as const, label: 'Check the sums', run: recalc }]),
					...(!wide && hasPhoto ? [{ icon: 'info' as const, label: 'Photo info', run: () => { showBill(); void toggleInfo(); } }] : []),
					...(receipt.state === 'cash' || receipt.state === 'ignored' ? [{ icon: 'undo' as const, label: 'Back to the bills to link', run: () => store.unlinkReceipt(receipt.id) }] : []),
					...(receipt.state !== 'cash' && receipt.state !== 'linked' && !kind.income ? [{ icon: 'cash' as const, label: 'Paid in cash', run: () => store.receiptCash(receipt.id) }] : []),
					...(receipt.state !== 'ignored' && receipt.state !== 'linked' ? [{ icon: 'ban' as const, label: kind.id === 'bill' ? 'Not a bill' : 'Not needed', run: () => store.receiptIgnore(receipt.id) }] : []),
					...(hasPhoto && items.length && kind.id === 'bill' ? [{ icon: 'crop' as const, label: store.cropping ? 'Cutting product photos…' : 'Cut product photos again', run: () => store.recropPhotos(receipt.id), disabled: store.cropping }] : []),
					...(wide ? [] : again.map((m) => ({ ...m, disabled: receipt.scanning || finding }))),
					...(!receipt.scanning && receipt.state !== 'ignored' && kind.joins
						? [
								{ icon: 'join' as const, label: 'Join with another bill', run: startJoin },
								{ icon: 'image' as const, label: 'Add another screenshot', run: () => fileEl?.click() }
							]
						: []),
					...(loose ? [{ icon: 'unlink' as const, label: photo === loose ? 'Separate this photo' : 'Separate the second photo', run: () => { shot = 0; void store.separatePage(loose); } }] : []),
					...(kind.joins && !receipt.scanning && receipt.state !== 'ignored' && (!delivery || delivery.state === 'not_online') ? [{ icon: 'truck' as const, label: 'Wait for delivery', run: () => void store.setDelivery(txn ? { txnId: txn.id } : { billId: receipt.id }, 'wait') }] : []),
					...(!receipt.scanning ? [{ icon: 'up' as const, label: 'Share', run: () => (sharing = true) }] : []),
					{ icon: 'trash' as const, label: 'Remove', ask: 'Hold to remove it', danger: true, run: remove }
				]
	);
	function remove() {
		const id = receipt.id;
		// The next bill of the list takes its place; the last one closes the window.
		if (ids.length > 1) step(ids[at + 1] ? 1 : -1);
		else close();
		store.removeReceipt(id);
	}

	// ---- category, trip and note: on the payment, or waiting on the bill for it ----
	const plan = $derived(receipt?.plan ?? { category: '', subcategory: '', tripId: null, note: '' });
	const tripId = $derived(txn ? (txn.tripId ?? '') : (plan.tripId ?? ''));
	function setCat(category: string, subcategory: string) {
		picking = false;
		if (txn) store.setCategory(txn, category, subcategory, true);
		else store.planReceipt(receipt.id, { ...plan, category, subcategory });
	}
	function setTrip(v: string) {
		if (!txn) return void store.planReceipt(receipt.id, { ...plan, tripId: v || null });
		if (v) store.addToTrip(v, txn.id);
		else if (txn.tripId != null) store.removeFromTrip(txn.tripId, txn.id);
	}
	function openPayment(id: string) {
		close();
		setTimeout(() => openTransaction(id), 60); // the Back entry of this window goes first
	}
	/** Close, then go: the Back entry of this window goes first. */
	function leave(path: string) {
		close();
		setTimeout(() => goto(path), 60);
	}

	// ---- a new bill learns one thing: the values can be tapped ----
	const HINT = 'pw.billhint';
	let hint = $state(!localStorage.getItem(HINT));
	const gotIt = () => (hint = false);
	// Shown for one visit only, whether or not it was closed.
	$effect(() => {
		if (hint && items.length) localStorage.setItem(HINT, '1');
	});

	// ---- open and close: Back closes the window ----
	let pushed = false;
	let quiet = false;
	let box = $state<HTMLElement>();
	function close() {
		sure(() => {
			store.closeViewer();
			dropEntry();
		});
	}
	function dropEntry() {
		if (!pushed) return;
		pushed = false;
		quiet = true;
		history.back();
	}
	function minimise() {
		sure(() => {
			store.viewerMin = true;
			dropEntry();
		});
	}
	async function restore() {
		store.viewerMin = false;
		enter();
		await tick();
		box?.focus();
	}
	function enter() {
		history.pushState({ ...history.state, billViewer: true }, '');
		pushed = true;
	}
	onMount(() => {
		const before = document.activeElement as HTMLElement | null;
		enter();
		box?.focus();
		const pop = () => {
			if (quiet) {
				quiet = false;
				return;
			}
			if (!pushed) return;
			pushed = false;
			if (splitting && unsaved) {
				enter(); // Back asks too
				held = close;
				return;
			}
			store.closeViewer();
		};
		addEventListener('popstate', pop);
		return () => {
			setTimeout(() => removeEventListener('popstate', pop), 300);
			before?.focus?.({ preventScroll: true });
		};
	});
	// Opened again from the list while it was a card in the corner.
	$effect(() => {
		if (!store.viewerMin && !untrack(() => pushed)) untrack(() => enter());
	});
	$effect(() => {
		const cover = !min;
		document.documentElement.style.setProperty('--toast-lift', cover && !wide ? '64px' : '0px');
		document.body.style.overflow = cover ? 'hidden' : '';
		return () => {
			document.documentElement.style.removeProperty('--toast-lift');
			document.body.style.overflow = '';
		};
	});
	// A bill that is gone (removed elsewhere) closes the window.
	$effect(() => {
		if (receipt || !store.snap) return;
		untrack(() => {
			// Joined into another one: that one takes its place.
			const now = store.receipts.find((r: any) => r.pages?.some((p: any) => p.id === store.viewerId));
			if (now) store.viewerId = now.id;
			else close();
		});
	});
	function keys(e: KeyboardEvent) {
		if (min || e.defaultPrevented) return;
		const el = e.target as HTMLElement;
		if (el?.closest?.('input,textarea,select,dialog')) return;
		if (e.key === 'Tab' && box) {
			const all = [...box.querySelectorAll<HTMLElement>('button:not(:disabled),input,select,a[href],[tabindex="0"]')].filter((x) => x.offsetParent);
			const [a, z] = [all[0], all[all.length - 1]];
			if (e.shiftKey && (document.activeElement === a || document.activeElement === box)) { e.preventDefault(); z?.focus(); }
			else if (!e.shiftKey && document.activeElement === z) { e.preventDefault(); a?.focus(); }
			return;
		}
		if (e.ctrlKey || e.metaKey || e.altKey) return;
		if (e.key === 'Escape') {
			if (held) held = null;
			else if (linking) linking = false;
			else if (joining) joining = false;
			else if (picking) picking = false;
			else if (splitting) toggleSplit();
			else if (arrange) arrange = false;
			else close();
		} else if (e.key === 'ArrowLeft') step(-1);
		else if (e.key === 'ArrowRight') step(1);
		else return;
		e.preventDefault();
	}

	// ---- phone: a sideways swipe on the bill goes to the next one ----
	let sw: { x: number; y: number; id: number } | null = null;
	const swDown = (e: PointerEvent) => {
		if (e.pointerType === 'touch' && !(e.target as HTMLElement).closest('input,select')) sw = { x: e.clientX, y: e.clientY, id: e.pointerId };
	};
	const swUp = (e: PointerEvent) => {
		if (!sw || sw.id !== e.pointerId) return;
		const dx = e.clientX - sw.x;
		const dy = e.clientY - sw.y;
		sw = null;
		if (Math.abs(dx) < 80 || Math.abs(dx) < Math.abs(dy) * 2) return;
		// The click that ends the swipe must not open a field.
		(e.currentTarget as HTMLElement).addEventListener('click', (c) => { c.stopPropagation(); c.preventDefault(); }, { capture: true, once: true });
		step(dx < 0 ? 1 : -1);
	};

	// ---- the card in the corner: drag it out of the way ----
	let cx = $state(0);
	let cy = $state(0);
	function cardDrag(e: PointerEvent) {
		if ((e.target as HTMLElement).closest('button')) return;
		const el = e.currentTarget as HTMLElement;
		el.setPointerCapture(e.pointerId);
		const r = el.getBoundingClientRect();
		const [x0, y0, ox, oy] = [e.clientX, e.clientY, cx, cy];
		const lim = (v: number, a: number, b: number) => Math.min(b, Math.max(a, v));
		const move = (m: PointerEvent) => {
			cx = ox + lim(m.clientX - x0, 8 - r.left, innerWidth - 8 - r.right);
			cy = oy + lim(m.clientY - y0, 8 - r.top, innerHeight - 8 - r.bottom);
		};
		const up = () => {
			el.removeEventListener('pointermove', move);
			el.removeEventListener('pointerup', up);
		};
		el.addEventListener('pointermove', move);
		el.addEventListener('pointerup', up);
	}
	// Share the bill: with its split when there is one, else the bill alone.
	let sharing = $state(false);
	// A split kept on this device while the bill waits for its payment counts too.
	const heldSplit = $derived.by(() => {
		const h = receipt ? splits.at[receipt.id] : null;
		if (!h?.draft?.people?.length) return null;
		const res = S.splitState(h.draft, h.lines, h.total)?.res;
		return { paid: h.total, detail: h.draft, myShare: S.minePart(h.draft, h.lines, res), people: h.draft.people.map((n: string) => ({ person: n, share: res?.shares?.[n] ?? 0 })) };
	});
	// The picks saved on the bill itself (who had which item), when its payment has no split yet.
	const billSplit = $derived.by(() => {
		if (!receipt) return null;
		const names: string[] = [];
		for (const a of Object.values(receipt.assign ?? {}) as any[]) for (const n of a.people ?? []) if (!names.some((x) => x.toLowerCase() === String(n).toLowerCase())) names.push(String(n));
		if (!names.length) return null;
		const paid = Math.abs(Number(txn?.amount)) || Number(receipt.total) || 0;
		const lines = S.billLines(receipt, paid);
		const detail = S.itemDetail(null, names.map((n) => ({ person: n, share: 0 })), receipt.assign, lines, paid);
		if (!detail) return null;
		const d = { ...detail, overrides: {} };
		const res = S.splitState(d, lines, paid)?.res;
		return { paid, detail: d, myShare: S.minePart(d, lines, res), people: names.map((n) => ({ person: n, share: res?.shares?.[n] ?? 0 })) };
	});
	const shareM = $derived(sharing && receipt ? shareModel(receipt.merchant || 'Bill', M.formatFullDate(receipt.date ?? txn?.date ?? ''), txn?.split ?? heldSplit ?? billSplit ?? { paid: Number(receipt.total) || Math.abs(Number(txn?.amount)) || 0, myShare: 0, people: [] }, receipt) : null);
</script>

<svelte:window onkeydown={keys} />
<input bind:this={fileEl} type="file" accept="image/*,application/pdf" hidden onchange={(e) => addShot(e.currentTarget.files)} />

{#snippet mainAction()}
	{#if waiting && !guess && (needsLink(receipt) || kind.waits)}
		<Button kind="main" pressed={linking} onclick={toggleLink}><Icon name="link" size={17} /> Link<span class="long">&nbsp;to a payment</span></Button>
	{:else if waiting}
		<Button pressed={linking} onclick={toggleLink}><Icon name="search" size={17} /> Another<span class="long">&nbsp;payment</span></Button>
	{/if}
{/snippet}

{#if receipt && mark && cat}
	{#if min}
		<!-- svelte-ignore a11y_no_static_element_interactions -->
		<aside class="mini" aria-label="Open bill" style="transform: translate({cx}px, {cy}px)" onpointerdown={cardDrag} in:rise={{ y: 16, duration: 220 }}>
			{#if hasPhoto}<img src={store.smallPhotoUrl(receipt.id)} alt="" draggable="false" />{:else}<CatAvatar category={cat.category} sub={cat.subcategory} amount={-1} size={40} />{/if}
			<span class="mt"><b>{title}</b><span class="num">{rs(receipt.total)}</span></span>
			<IconBtn icon="expand" label="Open the bill again" tip="top" onclick={restore} />
			<IconBtn icon="close" label="Close" tip="left" onclick={close} />
		</aside>
	{:else}
		<div class="viewer" bind:this={box} role="dialog" aria-modal="true" aria-label="Bill: {title}" class:wide tabindex="-1" in:rise={{ y: 14, duration: 220 }}>
			<header class="top">
				{#if !wide}<IconBtn icon="left" label="Back" tip="end" onclick={close} />{/if}
				<div class="ttl">
					<h2>{title}</h2>
						<KindChip {receipt} busy={finding} />
					<span class="state {mark.tone}"><Icon name={mark.icon as any} size={13} />{mark.label}</span>
				</div>
				{#if ids.length > 1}
					<nav aria-label="Other bills">
						{#if wide}<IconBtn icon="left" label="Previous bill" disabled={at <= 0} onclick={() => step(-1)} />{/if}
						<span class="num pos">{at + 1} / {ids.length}</span>
						{#if wide}<IconBtn icon="right" label="Next bill" disabled={at >= ids.length - 1} onclick={() => step(1)} />{/if}
					</nav>
				{/if}
				{#if wide}
					{#if store.wide}<IconBtn icon="minimise" label="Keep it in the corner" tip="left" onclick={minimise} />{/if}
					<IconBtn icon="close" label="Close" tip="left" onclick={close} />
				{/if}
			</header>

			{#if !wide && hasPhoto}
				<div class="which"><Segment full tabs label="Bill or photo" value={tab} options={[{ id: 'bill', label: kind.tab, icon: kind.icon }, { id: 'both', label: 'Both', icon: 'photoside', title: 'The photo above the bill, to compare them' }, { id: 'photo', label: 'Photo', icon: 'image' }]} onpick={(v) => (v === 'photo' ? sure(() => (tab = 'photo')) : (tab = v))} /></div>
			{/if}

			<div class="panes fold-{hasPhoto ? folded : 'photo'}" class:nophoto={!hasPhoto} class:both={!wide && hasPhoto && tab === 'both'} style="--pw: {paneW}px; --ph: {share * 100}%">
				{#if hasPhoto && (wide ? folded !== 'photo' : tab !== 'bill')}
					<section class="photo-pane" aria-label="Photo">
						<PhotoPane src={store.photoUrl(photo)} count={photos.length} at={photos.indexOf(photo)} onat={showPhoto} onturn={(by) => store.turnPhoto(photo, by)} alt="Photo of the bill from {title}">
							{#snippet extra()}
								{#if wide}
									<IconBtn icon="info" label="Photo info" on={showInfo} onclick={toggleInfo} />
									{#if folded === 'bill'}<IconBtn icon="billside" label="Show the bill" tip="left" onclick={() => (folded = '')} />
									{:else}<IconBtn icon="photoside" label="Hide the photo" tip="left" onclick={() => (folded = 'photo')} />{/if}
								{/if}
							{/snippet}
						</PhotoPane>
						{#if wide && showInfo}{@render facts()}{/if}
					</section>
					{#if wide && !folded}
						<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
						<div class="grip" role="separator" aria-orientation="vertical" aria-label="Width of the photo" aria-valuenow={Math.round(paneW)} tabindex="0" onpointerdown={drag} onkeydown={gripKey}></div>
					{:else if !wide && tab === 'both'}
						<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
						<div class="grip flat" role="separator" aria-orientation="horizontal" aria-label="Height of the photo" aria-valuenow={Math.round(share * 100)} tabindex="0" onpointerdown={dragDown} onkeydown={shareKey}></div>
					{/if}
				{/if}

				{#if wide ? folded !== 'bill' : tab !== 'photo' || !hasPhoto}
					<section class="bill-pane" aria-label="Bill">
						{#if wide}
							<div class="tools" role="toolbar" aria-label="Bill tools">
								{#if hasPhoto && folded === 'photo'}<IconBtn icon="photoside" label="Show the photo" tip="end" onclick={() => (folded = '')} />{/if}
								{@render mainAction()}
								{#if canSplit}<IconBtn icon="users" label="Split with people" on={splitting} onclick={toggleSplit} />{/if}
								{#if canArrange}<IconBtn icon="pencil" label={arrange ? 'Done' : 'Edit the bill'} on={arrange} disabled={receipt.scanning} onclick={toggleArrange} />{/if}
								{#if kind.paper}<IconBtn icon="calculator" label="Check the sums" disabled={!items.length} onclick={recalc} />{/if}
								{#if again.length}<Menu icon="refresh" label="Read again" items={again} disabled={receipt.scanning || finding} />{/if}
								<span class="sp"></span>
								{#if hasPhoto && !folded}<IconBtn icon="billside" label="Hide the bill" tip="left" onclick={() => sure(() => (folded = 'bill'))} />{/if}
								<Menu items={more} />
							</div>
						{/if}

						<!-- svelte-ignore a11y_no_static_element_interactions -->
						<div class="scroll" bind:this={body} onpointerdown={swDown} onpointerup={swUp} onpointercancel={() => (sw = null)}>
							{#key receipt.id}
								<div class="col" in:rise={{ x: side * 22, y: 0, duration: 200 }}>
									{#if hint && (items.length || kind.id !== 'bill') && !linking && !splitting}
										<p class="hint"><Icon name="pencil" size={15} /><span>Something read wrong? Tap any value to correct it.</span><button type="button" onclick={gotIt}>Got it</button></p>
									{/if}
									{#if joining}
										<div transition:collapse={{ duration: 200 }}>
											<JoinPicker {receipt} oncancel={() => (joining = false)} onpick={(id) => { joining = false; void store.joinBills(receipt.id, id); }} />
										</div>
									{/if}
									{#if linking}
										<div transition:collapse={{ duration: 200 }}>
											<LinkPicker {receipt} oncancel={() => (linking = false)} onpick={(id) => { linking = false; void store.linkReceipt(receipt.id, id); }} />
										</div>
									{:else if txn}
										<LinkedPayment {receipt} {txn} onopen={() => openPayment(txn.id)} />
									{:else if guess && waiting}
										<LinkedPayment {receipt} txn={guess} guess onopen={() => openPayment(guess.id)} />
									{/if}
									{#if !linking && !txn && waiting && !receipt.scanning && Number(receipt.total) && (needsLink(receipt) || guess)}
										<LinkPicker {receipt} short not={guess?.id ?? ''} onmore={toggleLink} onpick={(id) => void store.linkReceipt(receipt.id, id)} />
									{/if}

									{#if delivery && delivery.state !== 'not_online'}<DeliveryLine d={delivery} />{/if}
									{#if readingPage}<p class="hint quiet" role="status"><Icon name="clock" size={15} /><span>Reading the added screenshot. Its lines join this bill when it is done.</span></p>
									{:else if badPage > 1}<p class="hint quiet"><Icon name="warning" size={15} /><span>Photo {badPage} could not be read. Type its lines here, or separate it.</span></p>{/if}

									{#if !wide && showInfo}{@render facts()}{/if}

									{#each others as o (o.id)}
										<button type="button" class="also" onclick={() => sure(() => (store.viewerId = o.id))}><Icon name={kindOf(o).icon} size={16} /><span>This payment also has: <b>{kindOf(o).label.toLowerCase()}</b></span><Icon name="right" size={14} /></button>
									{/each}
									{#if txn && !linking}<FuelBack t={txn} />{/if}
									{#if held}
										<div class="ask" role="alertdialog" aria-label="The split is not saved">
											<span>The split is not saved.</span>
											<Button onclick={throwAway}>Do not save</Button>
											<Button kind="main" first onclick={() => (held = null)}>Keep working</Button>
										</div>
									{/if}
									{#if splitting}
										<BillBoard {receipt} {txn} startUnlocked bind:active bind:unsaved />
										<div class="after">
											{#if txn}<Button onclick={() => sure(() => leave(`/split/${txn.id}`))}><Icon name="percent" size={16} /> Exact amounts and shares</Button>{/if}
											<Button onclick={toggleSplit}><Icon name="receipt" size={16} /> Back to the bill</Button>
										</div>
									{:else}
										<KindBody {receipt} {txn} editable={!receipt.scanning} {arrange} bind:active onsplit={toggleSplit} />
									{/if}

									{#if finding}
										<p class="hint quiet" role="status"><Icon name="clock" size={15} /><span>Finding the categories. This takes a few minutes; you can go on.</span></p>
									{:else if noCats && !receipt.scanning && !splitting}
										<p class="hint quiet"><Icon name="question" size={15} /><span>This bill has no categories yet.</span><button type="button" onclick={() => void store.findCategories(receipt.id)}>Find them</button></p>
									{/if}

									{#if receipt.state !== 'ignored' && !receipt.scanning}
										<div class="file" aria-label="Where this bill goes">
											{#if kind.category}<button type="button" class="chip" aria-expanded={picking} onclick={() => (picking = !picking)} aria-label="Category: {cat.category || 'none'}. Change">
												<CatAvatar category={cat.category} sub={cat.subcategory} amount={-1} size={24} badge={false} />
												{cat.category ? cat.category + (cat.subcategory ? ' › ' + cat.subcategory : '') : 'Pick a category'}{#if cat.by === 'suggested'}<small>suggested</small>{/if}
											</button>{/if}
											{#if store.trips.length && !kind.income && (tripId || arrange)}
												<label class="chip" class:unset={!tripId}>
													<Icon name="plane" size={16} />
													<select value={String(tripId)} onchange={(e) => setTrip(e.currentTarget.value)} aria-label="Trip">
														<option value="">No trip</option>
														{#each store.trips as tr (tr.id)}<option value={String(tr.id)}>{tr.name}</option>{/each}
													</select>
												</label>
											{/if}
											{#if !txn && (plan.note || arrange)}
												<label class="chip note" class:unset={!plan.note}>
													<Icon name="note" size={16} />
													<input value={plan.note ?? ''} placeholder="Add a note" maxlength="1000" aria-label="Note" onchange={(e) => store.planReceipt(receipt.id, { ...plan, note: e.currentTarget.value.trim() })} onkeydown={(e) => { if (e.key === 'Enter') e.currentTarget.blur(); }} />
												</label>
											{/if}
										</div>
										{#if picking}
											<div class="pick" transition:collapse={{ duration: 200 }} onintroend={(e) => e.currentTarget.scrollIntoView({ block: 'nearest', behavior: 'smooth' })}>
												{#if !txn && plan.category}<Button onclick={() => setCat('', '')}><Icon name="undo" size={16} /> Clear my choice</Button>{/if}
												<CategoryPicker amount={-1} current={cat.category} onpick={setCat} />
											</div>
										{/if}
										{#if waiting && (tripId || plan.note || plan.category || arrange)}<p class="later">These go onto the payment when the bill is linked.</p>{/if}
									{/if}
								</div>
							{/key}
						</div>
					</section>
				{/if}
			</div>

			{#if !wide}
				<div class="bottom" role="toolbar" aria-label="Bill tools">
					{@render mainAction()}
					<span class="sp"></span>
					{#if canSplit}<IconBtn icon="users" label="Split with people" tip="top" on={splitting} size={21} onclick={toggleSplit} />{/if}
					{#if canArrange}<IconBtn icon="pencil" label={arrange ? 'Done' : 'Edit the bill'} tip="top" on={arrange} disabled={receipt.scanning} size={21} onclick={toggleArrange} />{/if}
					<Menu items={more} up />
				</div>
			{/if}
		</div>
	{/if}
{/if}

{#snippet facts()}
	<div class="facts" transition:collapse={{ duration: 180 }}><PhotoFacts {info} /></div>
{/snippet}

{#if shareM}<ShareSheet m={shareM} person="" onclose={() => (sharing = false)} />{/if}

<style>
	.ask { position: sticky; top: 8px; z-index: 3; display: flex; flex-wrap: wrap; align-items: center; gap: 8px; margin: 0 0 12px; padding: 10px 12px; border-radius: var(--r-md); background: var(--raised); box-shadow: var(--elev); font-weight: 600; font-size: 14px; }
	.ask span { flex: 1 1 160px; }
	.viewer { position: fixed; inset: 0; z-index: 80; height: 100dvh; display: grid; grid-template-columns: minmax(0, 1fr); grid-template-rows: auto auto minmax(0, 1fr) auto; background: var(--bg); color: var(--fg); outline: none; }
	.viewer.wide { grid-template-rows: auto minmax(0, 1fr); }
	.top { position: relative; z-index: 3; display: flex; align-items: center; gap: 8px; padding: 8px 12px 8px 20px; padding-top: max(8px, env(safe-area-inset-top)); border-bottom: 1px solid var(--sep); }
	.viewer:not(.wide) .top { padding-left: 4px; border-bottom: 0; }
	.ttl { flex: 1; min-width: 0; display: flex; align-items: center; gap: 12px; }
	h2 { margin: 0; font-size: 18px; font-weight: 750; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	/* Phone: the name on its own line, the kind and the state under it. */
	.viewer:not(.wide) .ttl { flex-wrap: wrap; gap: 4px 8px; }
	.viewer:not(.wide) h2 { flex: 1 0 100%; font-size: 17px; }
	.state { flex: none; display: inline-flex; align-items: center; gap: 5px; padding: 3px 10px; border-radius: var(--r-pill); font-size: 12px; font-weight: 700; background: var(--chip); color: var(--dim-1); }
	.state.accent { background: var(--accent-container); color: var(--accent-text); }
	.state.credit { background: var(--credit-container); color: var(--credit); }
	.state.debit { background: var(--debit-container); color: var(--debit); }
	.state.pending { background: color-mix(in srgb, var(--pending) 15%, transparent); color: var(--pending); }
	nav { display: flex; align-items: center; gap: 2px; }
	.pos { padding: 0 6px; font-size: 13px; color: var(--dim-2); white-space: nowrap; }

	.which { margin: 0 12px 8px; }

	.panes { min-height: 0; display: grid; grid-template-columns: minmax(0, 1fr); grid-row: -2 / -1; }
	.viewer:not(.wide) .panes { grid-row: 3; }
	.wide .panes { grid-template-columns: min(var(--pw), max(300px, 100vw - 460px)) 9px minmax(0, 1fr); }
	.wide .panes.fold-photo, .wide .panes.fold-bill, .wide .panes.nophoto { grid-template-columns: minmax(0, 1fr); }
	.panes.both { grid-template-rows: minmax(120px, var(--ph)) 28px minmax(0, 1fr); }
	/* The keyboard is open, or the phone lies on its side: no room for two. The bill is what is worked on. */
	@media (max-height: 460px) {
		.panes.both { grid-template-rows: minmax(0, 1fr); }
		.panes.both > .photo-pane, .panes.both > .grip { display: none; }
	}
	.photo-pane { min-width: 0; min-height: 0; display: grid; grid-template-rows: minmax(0, 1fr) auto; }
	.grip { position: relative; cursor: col-resize; touch-action: none; }
	.grip::after { content: ''; position: absolute; inset: 0 4px; background: var(--sep); transition: background-color var(--t-fast) var(--ease-out); }
	.grip.flat { cursor: row-resize; }
	.grip.flat::after { inset: 12px auto auto 50%; width: 44px; height: 5px; margin-left: -22px; border-radius: 3px; background: var(--dim-3); }
	.grip:focus-visible::after { background: var(--accent); }
	@media (hover: hover) { .grip:hover::after { background: var(--accent); } }
	.bill-pane { container-type: inline-size; min-width: 0; min-height: 0; display: grid; grid-template-columns: minmax(0, 1fr); grid-template-rows: auto minmax(0, 1fr); }
	.viewer:not(.wide) .bill-pane { grid-template-rows: minmax(0, 1fr); }
	.tools { position: relative; z-index: 2; display: flex; align-items: center; gap: 4px; padding: 6px 12px; }
	.sp { flex: 1; }
	.scroll { min-height: 0; overflow: auto; overscroll-behavior: contain; padding: 4px 20px 32px; touch-action: pan-y; }
	.viewer:not(.wide) .scroll { padding: 2px 12px 24px; }
	.col { width: min(100%, 720px); margin: 0 auto; display: grid; grid-template-columns: minmax(0, 1fr); gap: 10px; align-content: start; }
	.bottom { position: relative; z-index: 3; display: flex; align-items: center; gap: 6px; padding: 8px 12px calc(8px + env(safe-area-inset-bottom)); background: var(--surface); border-top: 1px solid var(--sep); }
	.after { display: flex; flex-wrap: wrap; gap: 8px; }
	.hint { margin: 0; display: flex; align-items: center; gap: 9px; padding: 8px 8px 8px 13px; border-radius: var(--r-md); background: var(--accent-container); color: var(--accent-text); font-size: 13px; font-weight: 600; }
	.hint.quiet { background: var(--surface); color: var(--dim-1); }
	.hint span { flex: 1; }
	.hint button { min-height: var(--ctl-sm); padding: 0 11px; border-radius: var(--r-sm); font-weight: 750; background: rgb(var(--fg-rgb) / 0.09); }

	.also { display: flex; align-items: center; gap: 9px; min-height: 44px; padding: 0 14px; border-radius: var(--r-md); background: var(--surface); font-size: 14px; text-align: left; }
	.also span { flex: 1; }
	@media (hover: hover) { .also:hover { background: var(--chip-hover); } }
	.file { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 4px; }
	.chip { display: inline-flex; align-items: center; gap: 8px; min-height: 38px; max-width: 100%; padding: 0 13px 0 8px; border-radius: var(--r-pill); background: var(--chip); font-size: 14px; font-weight: 600; text-align: left; }
	label.chip { padding-left: 13px; }
	@media (hover: hover) { .chip:hover { background: var(--chip-hover); } }
	.chip small { font-size: 12px; font-weight: 500; color: var(--dim-2); }
	.chip :global(svg) { flex: none; }
	.chip.unset { color: var(--dim-2); }
	.chip select, .chip input { min-width: 0; border: 0; padding: 0; background: none; color: inherit; font-weight: 600; font-size: 14px; }
	.chip select option { background: var(--raised); color: var(--fg); }
	.chip.note { flex: 1 1 12em; }
	.chip.note input { width: 100%; outline: none; }
	.chip:focus-within { box-shadow: 0 0 0 2px var(--focus); }
	.pick { display: grid; gap: 10px; justify-items: start; }
	.pick > :global(.picker) { width: 100%; }
	.later { margin: -2px 4px 0; font-size: 13px; color: var(--dim-2); }
	.facts { padding: 10px 14px; font-size: 13px; background: var(--surface); border-radius: var(--r-md); }
	.photo-pane .facts { margin: 0 8px 8px; max-height: 45dvh; overflow-y: auto; }

	.mini { position: fixed; z-index: 70; right: 20px; bottom: 20px; width: 300px; display: flex; align-items: center; gap: 4px; padding: 8px; border-radius: var(--r-lg); background: var(--raised); box-shadow: var(--elev), inset 0 0 0 1px var(--hairline); cursor: grab; touch-action: none; user-select: none; }
	.mini:active { cursor: grabbing; }
	.mini img { width: 40px; height: 48px; object-fit: cover; object-position: top; border-radius: var(--r-sm); background: var(--sunken); }
	.mt { flex: 1; min-width: 0; padding-left: 8px; display: grid; font-size: 13px; }
	.mt b { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	.mt .num { color: var(--dim-1); }
	@media (pointer: coarse) { .chip { min-height: 44px; } }
	.long { margin-left: -8px; }
	@container (max-width: 470px) { .tools .long { display: none; } }
	/* Notches at the sides, when a phone is held sideways. */
	.viewer { padding-left: env(safe-area-inset-left); padding-right: env(safe-area-inset-right); }
	@media (max-width: 400px) {
		.ttl { gap: 8px; }
		.top .state { padding: 3px 8px; }
		.pos { padding: 0 2px; font-size: 12px; }
	}
	@media (max-width: 340px) { .bottom { gap: 2px; } }
	/* Little height (a phone held sideways): the bill gets it, not the bars. */
	@media (max-height: 480px) {
		.top { padding-top: max(2px, env(safe-area-inset-top)); padding-bottom: 2px; }
		.tools { padding-top: 2px; padding-bottom: 2px; }
		.which { margin-bottom: 4px; }
		.bottom { padding-top: 3px; padding-bottom: calc(3px + env(safe-area-inset-bottom)); }
	}
	.bottom :global(.b) { min-height: 44px; }
	@media (max-width: 899px) { .bottom :global(.b) { padding: 0 12px; } }
</style>
