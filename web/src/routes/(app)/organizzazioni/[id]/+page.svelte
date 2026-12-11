<script lang="ts">
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import PencilIcon from '@lucide/svelte/icons/pencil';
	import { api, type Schemas } from '#lib/api.js';
	import Chip from '#lib/components/app/chip.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import ContactPointsCard from '#lib/components/contacts/contact-points-card.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import ContactLogCard from './contact-log-card.svelte';
	import ActivityCard from '#lib/components/party/activity-card.svelte';
	import CustomFieldsCard from '#lib/components/party/custom-fields-card.svelte';
	import DocumentsHistory from '#lib/components/party/documents-history.svelte';
	import PartyHeader from '#lib/components/party/party-header.svelte';
	import PartyTabs, { type PartyTab } from '#lib/components/party/party-tabs.svelte';
	import RelationsCard from './relations-card.svelte';
	import ChargesCard from '#lib/components/party/charges-card.svelte';
	import MembershipCard from '#lib/components/party/membership-card.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	const o = $derived(data.organization);
	const id = $derived(o.id ?? '');
	const customGroups = $derived(data.fieldGroups.filter((g) => g.fields.some((f) => f.active)));
	// stesse sezioni e stesso ordine della scheda della persona, dove il contenuto è lo stesso;
	// tesseramento solo per un ente socio (o che lo è stato)
	const tabs = $derived<PartyTab[]>([
		{ id: 'panoramica', label: m.person_tab_overview() },
		...(data.members.length > 0
			? [{ id: 'tesseramento', label: m.person_tab_membership(), count: data.members.length }]
			: []),
		{ id: 'pagamenti', label: m.person_tab_payments(), count: data.charges.length },
		{ id: 'relazioni', label: m.relations_title(), count: data.relations.length },
		...(customGroups.length > 0 ? [{ id: 'campi', label: m.person_tab_custom() }] : []),
		{
			id: 'storico',
			label: m.person_tab_history(),
			count: data.logs.length + data.practices.length + data.tasks.length
		},
		{ id: 'registro', label: m.party_tab_changes() }
	]);
	const tab = $derived(
		tabs.find((t) => t.id === page.url.searchParams.get('sezione'))?.id ?? 'panoramica'
	);
	const tabHref = (t: string) =>
		`${resolve('/(app)/organizzazioni/[id]', { id })}${t === 'panoramica' ? '' : `?sezione=${t}`}`;
	const identity = $derived([
		[m.orgs_kind(), o.kind],
		[m.people_tax_code(), o.tax_code],
		[m.org_vat_number(), o.vat_number],
		[m.orgs_sdi(), o.sdi_code],
		[m.orgs_pec(), o.pec]
	]);
	/** Salva i campi personalizzati: l'organizzazione si aggiorna tutta, con solo i campi cambiati. */
	const saveCustom = (custom: Record<string, unknown>) =>
		api(`/organizations/${id}`, { method: 'PUT', body: { ...o, custom } });

	type P = Schemas['Practice'];
	type T = Schemas['TaskSummary'];
	const practiceColumns: Column<P>[] = [
		{ label: m.orgs_practices(), cell: practiceTitle, primary: true },
		{ label: m.practice_type(), cell: practiceType },
		{ label: m.pay_col_status(), cell: practiceState, end: true }
	];
	const taskColumns: Column<T>[] = [
		{ label: m.orgs_tasks(), cell: taskTitle, primary: true },
		{ label: m.tasks_project(), cell: taskProject, has: (t) => !!t.project_name },
		{ label: m.pay_col_status(), cell: taskStatus, end: true }
	];
</script>

{#snippet practiceTitle(p: P)}<span class="font-medium">{p.title}</span>{/snippet}
{#snippet practiceType(p: P)}<Badge variant="secondary">{p.type_name}</Badge>{/snippet}
{#snippet practiceState(p: P)}<Badge variant="outline">{p.state}</Badge>{/snippet}
{#snippet taskTitle(t: T)}<span class="font-medium">{t.title}</span>{/snippet}
{#snippet taskProject(t: T)}{t.project_name ?? '—'}{/snippet}
{#snippet taskStatus(t: T)}
	<Badge variant={t.overdue ? 'destructive' : 'outline'}>{t.status_name}</Badge>
{/snippet}

<svelte:head>
	<title>{o.name} · {m.app_name()}</title>
</svelte:head>

<PartyHeader
	crumbs={[{ label: m.nav_parties(), href: `${resolve('/(app)/anagrafica')}?tipo=organizzazioni` }]}
	name={o.name}
	subject={o}
	photoPath={`/organizations/${id}/photo`}
>
	{#snippet chips()}
		{#if o.kind}<Chip tone="muted">{o.kind}</Chip>{/if}
		{#if o.email}<a
				class="truncate text-sm text-muted-foreground underline-offset-4 hover:text-foreground hover:underline"
				href="mailto:{o.email}">{o.email}</a
			>{/if}
		{#if o.phone}<a
				class="text-sm text-muted-foreground tabular-nums underline-offset-4 hover:text-foreground hover:underline"
				href="tel:{o.phone}">{o.phone}</a
			>{/if}
	{/snippet}
	<Button variant="outline" href={resolve('/(app)/organizzazioni/[id]/modifica', { id })}>
		<PencilIcon data-icon="inline-start" />
		{m.edit()}
	</Button>
</PartyHeader>

<div class="flex w-full flex-col gap-4 [&_[data-slot=card]]:[--card-spacing:--spacing(4)]">
	<PartyTabs {tabs} current={tab} href={tabHref} />

	<div class="grid items-start gap-4 xl:grid-cols-2">
		{#if tab === 'panoramica'}
			<!-- dati da leggere, senza azioni proprie: sezioni, non una card -->
			<div class="col-span-full grid gap-6 border-b pb-6 lg:grid-cols-3">
				<section class="flex flex-col gap-2">
					<h2 class="text-sm font-semibold">{m.person_section_identity()}</h2>
					<dl class="grid grid-cols-[auto_1fr] gap-x-4 gap-y-2 text-sm">
						{#each identity as [label, value] (label)}
							<dt class="text-muted-foreground">{label}</dt>
							<dd>{value || '—'}</dd>
						{/each}
					</dl>
				</section>
				<ContactPointsCard
					owner={{ organization_id: id }}
					points={data.points}
					primary={{ email: o.email, phone: o.phone }}
				/>
				<section class="flex flex-col gap-2">
					<h2 class="text-sm font-semibold">{m.org_address()}</h2>
					<p class="text-sm">{o.address || '—'}</p>
				</section>
			</div>
		{:else if tab === 'tesseramento'}
			{#each data.members as member (member.id)}
				<div class="col-span-full flex flex-col gap-6">
					<MembershipCard {member} types={data.types} />
				</div>
			{/each}
		{:else if tab === 'pagamenti'}
			<div class="col-span-full">
				<ChargesCard
					person={id}
					organization
					charges={data.charges}
					payments={data.payments}
					credit={[]}
					payers={[{ id, name: o.name }]}
				/>
			</div>
			<div class="col-span-full"><DocumentsHistory party={id} /></div>
		{:else if tab === 'relazioni'}
			<div class="col-span-full">
				<RelationsCard organization={o} relations={data.relations} />
			</div>
		{:else if tab === 'campi'}
			{#each customGroups as group (group.id)}
				<CustomFieldsCard
					{group}
					values={(o.custom ?? {}) as Record<string, unknown>}
					lists={data.lists}
					save={saveCustom}
				/>
			{/each}
		{:else if tab === 'storico'}
			<div class="col-span-full"><ContactLogCard organization={o} logs={data.logs} /></div>
			{#if data.practices.length > 0}
				<PageSection title={m.orgs_practices()}>
					<DataTable
						rows={data.practices}
						key={(p) => p.id}
						name={(p) => p.title}
						label={m.orgs_practices()}
						columns={practiceColumns}
					/>
				</PageSection>
			{/if}
			{#if data.tasks.length > 0}
				<PageSection title={m.orgs_tasks()}>
					<DataTable
						rows={data.tasks}
						key={(t) => t.id}
						name={(t) => t.title}
						label={m.orgs_tasks()}
						columns={taskColumns}
						muted={(t) => t.category === 'closed'}
					/>
				</PageSection>
			{/if}
		{:else if tab === 'registro'}
			<div class="col-span-full"><ActivityCard party={id} /></div>
		{/if}
	</div>
</div>
