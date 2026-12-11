<script lang="ts">
	import { currentTabInView } from '#lib/tabs.svelte.js';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import PencilIcon from '@lucide/svelte/icons/pencil';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import PhotoField from '#lib/components/app/photo-field.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import ContactPointsCard from '#lib/components/contacts/contact-points-card.svelte';
	import { customValue } from '#lib/custom-fields.js';
	import { m } from '#lib/paraglide/messages.js';
	import ContactLogCard from './contact-log-card.svelte';
	import ActivityCard from '#lib/components/party/activity-card.svelte';
	import DocumentsHistory from '#lib/components/party/documents-history.svelte';
	import RelationsCard from './relations-card.svelte';
	import ChargesCard from '#lib/components/party/charges-card.svelte';
	import MembershipCard from '#lib/components/party/membership-card.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	const o = $derived(data.organization);
	// tesseramento solo per un ente socio (o che lo è stato)
	const tabs = $derived([
		{ id: 'panoramica', label: m.person_tab_overview() },
		...(data.members.length > 0 ? [{ id: 'tesseramento', label: m.person_tab_membership() }] : []),
		{ id: 'pagamenti', label: m.person_tab_payments() },
		{ id: 'fatture', label: m.orgs_invoices() },
		{ id: 'attivita', label: m.org_tab_activity() },
		{ id: 'registro', label: m.party_tab_changes() }
	]);
	const tab = $derived(
		tabs.find((t) => t.id === page.url.searchParams.get('sezione'))?.id ?? 'panoramica'
	);

	const identity = $derived(
		[
			[m.people_tax_code(), o.tax_code],
			[m.org_vat_number(), o.vat_number],
			[m.orgs_sdi(), o.sdi_code],
			[m.person_section_address(), o.address],
			// i campi personalizzati con un valore
			...data.fieldGroups
				.flatMap((g) => g.fields.filter((f) => f.active))
				.filter((f) => o.custom?.[f.key] != null && o.custom[f.key] !== '')
				.map((f) => [f.label, customValue(f, o.custom?.[f.key], data.lists)])
		].filter(([, value]) => value)
	);
</script>

<svelte:head>
	<title>{o.name} · {m.app_name()}</title>
</svelte:head>

<PageHeader
	crumbs={[{ label: m.nav_parties(), href: `${resolve('/(app)/anagrafica')}?tipo=organizzazioni` }]}
	title={o.name}
	description={o.kind ?? undefined}
>
	<Button
		variant="outline"
		href={resolve('/(app)/organizzazioni/[id]/modifica', { id: o.id ?? '' })}
	>
		<PencilIcon data-icon="inline-start" />
		{m.edit()}
	</Button>
</PageHeader>

<nav
	aria-label={m.person_tabs()}
	class="tabs-scroll flex flex-wrap items-center gap-1 border-b pb-2"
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

<div class="grid items-start gap-4 xl:grid-cols-2">
	{#if tab === 'panoramica'}
		<Card.Root class="col-span-full">
			<Card.Content class="grid gap-6 lg:grid-cols-3">
				<div class="lg:col-span-3">
					<PhotoField subject={o} path="/organizations/{o.id}/photo" />
				</div>
				{#if identity.length > 0}
					<dl class="grid h-fit grid-cols-[auto_1fr] gap-x-4 gap-y-2 text-sm lg:col-span-2">
						{#each identity as [label, value] (label)}
							<dt class="text-muted-foreground">{label}</dt>
							<dd>{value}</dd>
						{/each}
					</dl>
				{/if}
				<ContactPointsCard
					owner={{ organization_id: o.id ?? '' }}
					points={data.points}
					primary={{ email: o.email, phone: o.phone }}
				/>
			</Card.Content>
		</Card.Root>
		<RelationsCard organization={o} relations={data.relations} />
	{:else if tab === 'tesseramento'}
		{#each data.members as member (member.id)}
			<div class="col-span-full flex flex-col gap-6">
				<MembershipCard {member} types={data.types} />
			</div>
		{/each}
	{:else if tab === 'pagamenti'}
		<div class="col-span-full">
			<ChargesCard
				person={o.id ?? ''}
				organization
				charges={data.charges}
				payments={data.payments}
				credit={[]}
				payers={[{ id: o.id ?? '', name: o.name }]}
			/>
		</div>
	{:else if tab === 'fatture'}
		<div class="col-span-full"><DocumentsHistory party={o.id ?? ''} /></div>
	{:else if tab === 'registro'}
		<div class="col-span-full"><ActivityCard party={o.id ?? ''} /></div>
	{:else if tab === 'attivita'}
		<div class="col-span-full"><ContactLogCard organization={o} logs={data.logs} /></div>
		{#if data.practices.length > 0}
			<Card.Root>
				<Card.Header><Card.Title><h2>{m.orgs_practices()}</h2></Card.Title></Card.Header>
				<Card.Content>
					<ul class="flex flex-col divide-y rounded-md border">
						{#each data.practices as p (p.id)}
							<li class="flex flex-wrap items-center gap-2 px-3 py-2">
								<span class="flex-1 font-medium">{p.title}</span>
								<Badge variant="secondary">{p.type_name}</Badge>
								<Badge variant="outline">{p.state}</Badge>
							</li>
						{/each}
					</ul>
				</Card.Content>
			</Card.Root>
		{/if}
		{#if data.tasks.length > 0}
			<Card.Root>
				<Card.Header><Card.Title><h2>{m.orgs_tasks()}</h2></Card.Title></Card.Header>
				<Card.Content>
					<ul class="flex flex-col divide-y rounded-md border">
						{#each data.tasks as t (t.id)}
							<li
								class="flex flex-wrap items-center gap-2 px-3 py-2"
								class:opacity-60={t.category === 'closed'}
							>
								<span class="flex-1 font-medium">{t.title}</span>
								{#if t.project_name}<span class="text-xs text-muted-foreground"
										>{t.project_name}</span
									>{/if}
								<Badge variant={t.overdue ? 'destructive' : 'outline'}>{t.status_name}</Badge>
							</li>
						{/each}
					</ul>
				</Card.Content>
			</Card.Root>
		{/if}
	{/if}
</div>
