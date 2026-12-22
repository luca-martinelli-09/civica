<script lang="ts">
	import { currentTabInView } from '#lib/tabs.svelte.js';
	import { resolve } from '$app/paths';
	import PencilIcon from '@lucide/svelte/icons/pencil';
	import { page } from '$app/state';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import Chip from '#lib/components/app/chip.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { offerStatus } from '../status.js';
	import AddonsCard from './addons-card.svelte';
	import AssignmentDialog from './assignment-dialog.svelte';
	import PassCard from './pass-card.svelte';
	import EnrollmentsCard from './enrollments-card.svelte';
	import LoanKitCard from './loan-kit-card.svelte';
	import OptionsCard from './options-card.svelte';
	import PricesCard from './prices-card.svelte';
	import RequirementsCard from './requirements-card.svelte';
	import SchedulesCard from './schedules-card.svelte';
	import TeachersCard from './teachers-card.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	const offer = $derived(data.detail.offer);
	const can = (permission: string) => data.me.permissions.includes(permission);
	const schedules = $derived(can('offer.manage') || can('assignment.write'));
	const tabs = $derived([
		{ id: 'iscrizioni', label: m.offer_tab_enrollments() },
		{ id: 'programma', label: m.offer_tab_schedule() },
		...(data.me.permissions.includes('person.read')
			? [
					{ id: 'prezzi', label: m.offer_tab_prices() },
					{ id: 'regole', label: m.offer_tab_rules() }
				]
			: [])
	]);
	const tab = $derived(
		tabs.find((t) => t.id === page.url.searchParams.get('sezione'))?.id ?? 'iscrizioni'
	);
	let assigning = $state<{ id: string; name: string } | null>(null);
</script>

<svelte:head><title>{offer.name} · {m.offers_title()} · {data.site.name}</title></svelte:head>

<PageHeader
	title={offer.name}
	crumbs={[{ label: m.offers_title(), href: resolve('/(app)/offerte') }]}
>
	<Chip tone={offer.status === 'published' ? 'accent' : 'muted'}>
		{offerStatus[offer.status]?.() ?? offer.status}
	</Chip>
	{#if offer.type_name}<Chip tone="muted">{offer.type_name}</Chip>{/if}
	<Chip tone="muted">
		{offer.capacity
			? m.offers_taken_of({ taken: offer.taken, capacity: offer.capacity })
			: m.offers_taken({ taken: offer.taken })}
	</Chip>
	{#if offer.waitlisted > 0}
		<Chip tone="warning">{m.offers_waitlisted({ count: offer.waitlisted })}</Chip>
	{/if}
	{#if can('offer.manage')}
		<Button variant="outline" href={resolve('/(app)/offerte/[id]/modifica', { id: offer.id })}>
			<PencilIcon data-icon="inline-start" />
			{m.offers_edit()}
		</Button>
	{/if}
	{#snippet toolbar()}
		<nav
			aria-label={m.person_tabs()}
			class="tabs-scroll flex flex-wrap items-center gap-1"
			{@attach currentTabInView}
		>
			{#each tabs as t (t.id)}
				<Button
					size="sm"
					variant={tab === t.id ? 'secondary' : 'ghost'}
					href={`?sezione=${t.id}`}
					aria-current={tab === t.id ? 'page' : undefined}
					data-sveltekit-reset={false}
					data-sveltekit-replacestate
				>
					{t.label}
				</Button>
			{/each}
		</nav>
	{/snippet}
</PageHeader>

<div class="grid items-stretch gap-4 xl:grid-cols-2">
	{#if tab === 'iscrizioni'}
		<div class="col-span-full">
			<EnrollmentsCard
				offer={offer.id}
				options={data.detail.options}
				enrollments={data.enrollments}
				addons={data.addons}
				offers={data.offers}
				teachers={data.teachers}
				onassign={can('assignment.write')
					? (e) => (assigning = { id: e.id, name: `${e.first_name} ${e.last_name}` })
					: undefined}
			/>
		</div>
	{:else if tab === 'programma'}
		<TeachersCard offer={offer.id} teachers={data.teachers} editable={schedules} />
		<SchedulesCard
			offer={offer.id}
			startsOn={offer.starts_on}
			schedules={data.schedules}
			spaces={data.spaces}
			editable={schedules}
		/>
	{:else if tab === 'prezzi'}
		<div class="col-span-full">
			<PricesCard
				offer={offer.id}
				prices={data.prices}
				natures={data.natures}
				categories={data.categories}
				plans={data.plans}
				units={data.units}
				membershipTypes={data.membershipTypes.filter((t) => t.active)}
			/>
		</div>
		<PassCard offer={offer.id} rule={data.passRule} spaces={data.spaces} />
		<AddonsCard offer={offer.id} addons={data.addons} offers={data.offers} />
	{:else if tab === 'regole'}
		<OptionsCard offer={offer.id} options={data.detail.options} />
		<RequirementsCard offer={offer.id} requirements={data.detail.requirements} />
		<div class="col-span-full">
			{#if data.loanKit}
				<LoanKitCard
					offer={offer.id}
					kit={data.loanKit}
					pending={data.kitPending}
					categories={data.assetCategories}
				/>
			{/if}
		</div>
	{/if}
</div>

<AssignmentDialog bind:enrollment={assigning} spaces={data.spaces} />
