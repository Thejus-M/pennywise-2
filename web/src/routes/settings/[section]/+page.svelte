<script lang="ts">
	import { page } from '$app/state';
	import type { Component } from 'svelte';
	import Button from '#lib/ui/Button.svelte';
	import Skeleton from '#lib/ui/Skeleton.svelte';
	import EmptyState from '#lib/ui/EmptyState.svelte';
	import { settings } from '#lib/settings/state.svelte.ts';
	import { SECTIONS, type SectionId } from '#lib/settings/index.ts';
	import Records from '#lib/settings/Records.svelte';
	import Look from '#lib/settings/Look.svelte';
	import Calendar from '#lib/settings/Calendar.svelte';
	import About from '#lib/settings/About.svelte';
	import Developer from '#lib/settings/Developer.svelte';
	import Advanced from '#lib/settings/Advanced.svelte';
	import Ai from '#lib/settings/Ai.svelte';
	import Cleanup from '#lib/settings/Cleanup.svelte';
	import Pages from '#lib/settings/Pages.svelte';
	import People from '#lib/settings/People.svelte';
	import BanksCard from '#lib/shell/BanksCard.svelte';
	import RulesCard from '#lib/shell/RulesCard.svelte';
	import SecurityCard from '#lib/shell/SecurityCard.svelte';
	import InstallCard from '#lib/shell/InstallCard.svelte';

	const parts: Record<SectionId, Component> = { look: Look, banks: BanksCard, rules: RulesCard, cleanup: Cleanup, ai: Ai, calendar: Calendar, app: InstallCard, security: SecurityCard, people: People, about: About, pages: Pages, records: Records, advanced: Advanced, developer: Developer };
	const id = $derived(page.params.section as SectionId);
	const Part = $derived(settings.sections.some((s) => s.id === id) ? parts[id] : null);
	const waits = $derived(!settings.me && SECTIONS.some((s) => s.id === id && s.only));
</script>

{#if Part}
	<Part />
{:else if waits && settings.failed.me}
	<EmptyState error title="This page did not load"><Button onclick={() => settings.load()}>Try again</Button></EmptyState>
{:else if waits}
	<Skeleton rows={3} />
{:else}
	<EmptyState title="There is no such page in Settings" text="It may have moved."><Button href="/settings">All settings</Button></EmptyState>
{/if}
