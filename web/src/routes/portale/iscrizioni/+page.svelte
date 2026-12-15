<script lang="ts">
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import SearchIcon from '@lucide/svelte/icons/search';
	import { resolve } from '$app/paths';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import { Input } from '#lib/components/ui/input/index.js';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import EnrollmentCard from '../enrollment-card.svelte';
	import { shown } from '../famiglia.svelte.js';
	import FoldSection from '../fold-section.svelte';
	import { dues } from '../rate.js';
	import type { PageProps } from './$types';

	/**
	 * Le iscrizioni in una pagina: in cima quelle in corso della famiglia, sotto le attività aperte
	 * (ognuna apre l'iscrizione a passi), in fondo, chiuse, le concluse.
	 */
	let { data }: PageProps = $props();

	const ids = $derived(new Set(shown(data.family).map((p) => p.id)));
	const many = $derived(ids.size > 1);
	const mine = $derived(data.people.filter((d) => ids.has(d.person.id)));
	const open = $derived(dues(mine));
	const all = $derived(mine.flatMap((d) => d.enrollments.map((e) => ({ e, d }))));
	const ENDED = ['withdrawn', 'transferred', 'rejected'];
	const current = $derived(all.filter((x) => !ENDED.includes(x.e.status)));
	const ended = $derived(all.filter((x) => ENDED.includes(x.e.status)));
	const left = (x: (typeof all)[number]) =>
		open.filter((i) => i.person.id === x.d.person.id && i.offer_id === x.e.offer_id);
	const charged = (x: (typeof all)[number]) => x.d.charges.some((c) => c.offer_id === x.e.offer_id);

	let search = $state('');
	const found = $derived(
		data.offers.filter((o) =>
			`${o.name} ${o.description ?? ''}`.toLowerCase().includes(search.trim().toLowerCase())
		)
	);
	const period = (o: (typeof data.offers)[number]) =>
		o.starts_on && o.ends_on
			? m.portal_offer_period({ from: date(o.starts_on), to: date(o.ends_on) })
			: o.starts_on
				? m.portal_offer_from({ date: date(o.starts_on) })
				: '';
	const GRID = 'grid gap-3 sm:grid-cols-2 lg:grid-cols-3';
</script>

<svelte:head><title>{m.portal_nav_enrollments()} · {data.site.name}</title></svelte:head>

<PageHeader
	title={m.portal_nav_enrollments()}
	description={m.portal_enrollments_page_description()}
/>

<PageSection title={m.portal_enrollments_current()} count={current.length} bare>
	{#if current.length === 0}
		<p class="rounded-xl bg-card px-5 py-3 text-sm ring-1 ring-foreground/10">
			{m.portal_no_enrollments_now()}
		</p>
	{:else}
		<ul class={GRID}>
			{#each current as x (x.e.id)}
				<li>
					<EnrollmentCard e={x.e} person={x.d.person} due={left(x)} charged={charged(x)} {many} />
				</li>
			{/each}
		</ul>
	{/if}
</PageSection>

<section id="iscriviti" class="flex scroll-mt-20 flex-col gap-3">
	<div class="flex flex-wrap items-center justify-between gap-3">
		<h2 class="type-section">{m.portal_enroll_section()}</h2>
		{#if data.offers.length > 4}
			<div class="relative w-full sm:w-72">
				<SearchIcon
					class="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-muted-foreground"
					aria-hidden="true"
				/>
				<Input
					type="search"
					class="h-11 bg-card pl-9"
					aria-label={m.portal_offer_search()}
					placeholder={m.portal_offer_search()}
					bind:value={search}
				/>
			</div>
		{/if}
	</div>
	{#if data.offers.length === 0}
		<EmptyState title={m.portal_no_offers()} />
	{:else if found.length === 0}
		<EmptyState title="" filtered onclear={() => (search = '')} />
	{:else}
		<ul class={GRID}>
			{#each found as o (o.id)}
				<li>
					<a
						href={resolve('/portale/iscrizione/[id]', { id: o.id })}
						class="flex h-full items-center gap-3 rounded-xl bg-card p-4 ring-1 ring-foreground/10 outline-none hover:bg-muted/40 focus-visible:ring-[3px] focus-visible:ring-ring"
					>
						<span class="flex min-w-0 flex-1 flex-col gap-1">
							<span class="font-semibold">{o.name}</span>
							<span class="text-sm text-muted-foreground">
								{[
									period(o),
									o.base_cents ? m.portal_offer_price({ amount: money(o.base_cents) }) : ''
								]
									.filter(Boolean)
									.join(' · ')}
							</span>
							{#if o.description}
								<span class="line-clamp-2 text-sm">{o.description}</span>
							{/if}
						</span>
						<ChevronRightIcon class="shrink-0 text-muted-foreground" aria-hidden="true" />
					</a>
				</li>
			{/each}
		</ul>
	{/if}
</section>

{#if ended.length}
	<FoldSection title={m.portal_enrollments_ended()} count={ended.length}>
		<ul class={GRID}>
			{#each ended as x (x.e.id)}
				<li>
					<EnrollmentCard e={x.e} person={x.d.person} due={left(x)} charged={charged(x)} {many} />
				</li>
			{/each}
		</ul>
	</FoldSection>
{/if}
