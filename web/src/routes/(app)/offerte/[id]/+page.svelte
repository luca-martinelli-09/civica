<script lang="ts">
	import { resolve } from '$app/paths';
	import ArrowLeftIcon from '@lucide/svelte/icons/arrow-left';
	import PencilIcon from '@lucide/svelte/icons/pencil';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import OfferDialog from '../offer-dialog.svelte';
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
	let editing = $state(false);
	let assigning = $state<{ id: string; name: string } | null>(null);
</script>

<svelte:head><title>{offer.name} · {m.offers_title()} · {m.app_name()}</title></svelte:head>

<header class="flex flex-col gap-2">
	<Button variant="ghost" size="sm" class="self-start" href={resolve('/(app)/offerte')}>
		<ArrowLeftIcon data-icon="inline-start" />
		{m.offers_back()}
	</Button>
	<div class="flex flex-wrap items-end justify-between gap-3">
		<div class="flex flex-col gap-1">
			<h1 class="text-[28px] leading-tight font-[650] tracking-[-0.02em]">{offer.name}</h1>
			<div class="flex flex-wrap items-center gap-2 text-muted-foreground">
				<Badge variant={offer.status === 'published' ? 'secondary' : 'outline'}>
					{offerStatus[offer.status]?.() ?? offer.status}
				</Badge>
				{offer.type_name ?? ''} ·
				{offer.capacity
					? m.offers_taken_of({ taken: offer.taken, capacity: offer.capacity })
					: m.offers_taken({ taken: offer.taken })}
				{#if offer.waitlisted > 0}· {m.offers_waitlisted({ count: offer.waitlisted })}{/if}
			</div>
		</div>
		<Button variant="outline" onclick={() => (editing = true)}>
			<PencilIcon data-icon="inline-start" />
			{m.offers_edit()}
		</Button>
	</div>
</header>

<div class="grid max-w-6xl gap-4 xl:grid-cols-2">
	<div class="flex flex-col gap-4">
		<EnrollmentsCard
			offer={offer.id}
			options={data.detail.options}
			enrollments={data.enrollments}
			addons={data.addons}
			offers={data.offers}
			onassign={(e) => (assigning = { id: e.id, name: `${e.first_name} ${e.last_name}` })}
		/>
		<TeachersCard offer={offer.id} teachers={data.teachers} />
		<SchedulesCard
			offer={offer.id}
			startsOn={offer.starts_on}
			schedules={data.schedules}
			spaces={data.spaces}
		/>
		<RequirementsCard offer={offer.id} requirements={data.detail.requirements} />
	</div>
	<div class="flex flex-col gap-4">
		<PricesCard
			offer={offer.id}
			prices={data.prices}
			natures={data.natures}
			categories={data.categories}
			plans={data.plans}
			units={data.units}
			membershipTypes={data.membershipTypes.filter((t) => t.active)}
		/>
		<OptionsCard offer={offer.id} options={data.detail.options} />
		<PassCard offer={offer.id} rule={data.passRule} spaces={data.spaces} />
		<AddonsCard offer={offer.id} addons={data.addons} offers={data.offers} />
		<LoanKitCard
			offer={offer.id}
			kit={data.loanKit}
			pending={data.kitPending}
			categories={data.assetCategories}
		/>
	</div>
</div>

<AssignmentDialog bind:enrollment={assigning} spaces={data.spaces} />

<OfferDialog
	bind:open={editing}
	{offer}
	types={data.types}
	units={data.units}
	seasons={data.seasons}
/>
