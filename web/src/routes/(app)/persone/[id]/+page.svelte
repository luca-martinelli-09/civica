<script lang="ts">
	import { goto, invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import CopyIcon from '@lucide/svelte/icons/copy';
	import EllipsisIcon from '@lucide/svelte/icons/ellipsis';
	import FlowerIcon from '@lucide/svelte/icons/flower';
	import TriangleAlertIcon from '@lucide/svelte/icons/triangle-alert';
	import MergeIcon from '@lucide/svelte/icons/merge';
	import PencilIcon from '@lucide/svelte/icons/pencil';
	import Trash2Icon from '@lucide/svelte/icons/trash-2';
	import { api, ApiError } from '#lib/api.js';
	import PhotoField from '#lib/components/app/photo-field.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import * as DropdownMenu from '#lib/components/ui/dropdown-menu/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { countryName } from '#lib/countries.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { severityLabel, severityVariant } from '#lib/severity.js';
	import ContactPointsCard from '#lib/components/contacts/contact-points-card.svelte';
	import AccessCard from './access-card.svelte';
	import CustomFieldsCard from './custom-fields-card.svelte';
	import DocumentsCard from './documents-card.svelte';
	import IssuedCard from './issued-card.svelte';
	import FamilyCard from './family-card.svelte';
	import CardsCard from './cards-card.svelte';
	import ChargesCard from './charges-card.svelte';
	import TaxSummaryCard from './tax-summary-card.svelte';
	import LoansCard from './loans-card.svelte';
	import PayeeCard from './payee-card.svelte';
	import PrivacyCard from './privacy-card.svelte';
	import ConsentsCard from './consents-card.svelte';
	import GroupsCard from './groups-card.svelte';
	import RelationsCard from './relations-card.svelte';
	import RelationshipsCard from './relationships-card.svelte';
	import TasksCard from './tasks-card.svelte';
	import TimelineCard from './timeline-card.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	const p = $derived(data.person);
	let confirmDelete = $state(false);
	let deceasedOpen = $state(false);
	let deceasedOn = $state(new Date().toISOString().slice(0, 10));
	let restoreError = $state<string | null>(null);

	/** Azioni che si annullano dalla scheda: ripristino, decesso, fusione. */
	async function act(action: () => Promise<unknown>) {
		restoreError = null;
		try {
			await action();
			await invalidateAll();
		} catch (e) {
			restoreError = e instanceof ApiError ? e.message : m.error_internal();
		}
	}
	const undoDeceased = () => act(() => api(`/persons/${p.id}/deceased`, { method: 'DELETE' }));
	const undoMerge = (id: string) => act(() => api(`/merges/${id}/undo`, { method: 'POST' }));
	const recordDeceased = () =>
		api(`/persons/${p.id}/deceased`, { method: 'POST', body: { deceased_on: deceasedOn } });

	async function moveToTrash() {
		await api(`/persons/${p.id}`, { method: 'DELETE' });
		await goto(resolve('/(app)/persone'));
	}

	const restore = () => act(() => api(`/persons/${p.id}/restore`, { method: 'POST' }));

	const date = (iso: string) =>
		new Date(iso).toLocaleDateString(getLocale(), { dateStyle: 'long' });
	const age = (iso: string) => {
		const birth = new Date(iso);
		const now = new Date();
		const before =
			now.getMonth() < birth.getMonth() ||
			(now.getMonth() === birth.getMonth() && now.getDate() < birth.getDate());
		return now.getFullYear() - birth.getFullYear() - (before ? 1 : 0);
	};
	const address = $derived(
		[p.street, [p.postal_code, p.city, p.province && `(${p.province})`].filter(Boolean).join(' ')]
			.filter(Boolean)
			.join(', ')
	);
</script>

<svelte:head>
	<title>{p.last_name} {p.first_name} · {m.app_name()}</title>
</svelte:head>

<header class="flex flex-wrap items-start justify-between gap-3">
	<div class="flex flex-col gap-1">
		<h1 class="text-[28px] leading-tight font-[650] tracking-[-0.02em]">
			{p.first_name}
			{p.last_name}
		</h1>
		<div class="flex flex-wrap items-center gap-2 text-muted-foreground">
			{#if p.birth_date}<span>{m.person_age({ age: age(p.birth_date) })}</span>{/if}
			{#if p.account_status === 'active'}<Badge variant="secondary">{m.person_has_account()}</Badge
				>{/if}
		</div>
	</div>
	{#if !p.deleted_at && !p.merged_into_person_id}
		<div class="flex gap-2">
			<Button variant="outline" href={resolve('/(app)/persone/[id]/modifica', { id: p.id })}>
				<PencilIcon data-icon="inline-start" />
				{m.edit()}
			</Button>
			<DropdownMenu.Root>
				<DropdownMenu.Trigger>
					{#snippet child({ props })}
						<Button {...props} variant="outline" size="icon" aria-label={m.person_more()}>
							<EllipsisIcon />
						</Button>
					{/snippet}
				</DropdownMenu.Trigger>
				<DropdownMenu.Content align="end">
					<DropdownMenu.Group>
						<DropdownMenu.Item onSelect={() => goto(resolve('/(app)/persone/doppioni'))}>
							<CopyIcon />
							{m.dup_title()}
						</DropdownMenu.Item>
						{#if !p.deceased_on}
							<DropdownMenu.Item onSelect={() => (deceasedOpen = true)}>
								<FlowerIcon />
								{m.deceased_record()}
							</DropdownMenu.Item>
						{/if}
						<DropdownMenu.Item variant="destructive" onSelect={() => (confirmDelete = true)}>
							<Trash2Icon />
							{m.person_trash()}
						</DropdownMenu.Item>
					</DropdownMenu.Group>
				</DropdownMenu.Content>
			</DropdownMenu.Root>
		</div>
	{/if}
</header>

<PhotoField
	subject={p}
	path={p.deleted_at || p.merged_into_person_id ? undefined : `/persons/${p.id}/photo`}
/>

{#if data.checks.length > 0}
	<Alert.Root class="max-w-4xl">
		<TriangleAlertIcon />
		<Alert.Title>{m.person_checks_title()}</Alert.Title>
		<Alert.Description>
			<ul class="flex flex-col gap-1">
				{#each data.checks as f (f.check_id)}
					<li class="flex flex-wrap items-center gap-2">
						<Badge variant={severityVariant(f.severity)}>{severityLabel(f.severity)}</Badge>
						{f.message}
					</li>
				{/each}
			</ul>
		</Alert.Description>
	</Alert.Root>
{/if}

{#if p.merged_into_person_id}
	<Alert.Root class="max-w-4xl">
		<MergeIcon />
		<Alert.Title>{m.merge_merged_banner()}</Alert.Title>
		<Alert.Description>
			<a
				class="underline underline-offset-4"
				href={resolve('/(app)/persone/[id]', { id: p.merged_into_person_id })}
				>{m.merge_open_kept()}</a
			>
		</Alert.Description>
	</Alert.Root>
{/if}

{#if p.deceased_on}
	<Alert.Root class="max-w-4xl">
		<FlowerIcon />
		<Alert.Title>{m.deceased_banner({ date: date(p.deceased_on) })}</Alert.Title>
		<Alert.Description class="flex flex-col items-start gap-2">
			{m.deceased_banner_description()}
			<Button size="sm" variant="outline" onclick={undoDeceased}>{m.deceased_undo()}</Button>
		</Alert.Description>
	</Alert.Root>
{/if}

{#each data.merges as merge (merge.id)}
	<Alert.Root class="max-w-4xl">
		<MergeIcon />
		<Alert.Title>
			{m.merge_done_banner({ name: merge.merged_name, date: date(merge.merged_at) })}
		</Alert.Title>
		<Alert.Description class="flex flex-col items-start gap-2">
			{m.merge_undo_until({ date: date(merge.undo_until) })}
			<Button size="sm" variant="outline" onclick={() => undoMerge(merge.id)}
				>{m.merge_undo()}</Button
			>
		</Alert.Description>
	</Alert.Root>
{/each}

{#if restoreError && !p.deleted_at}
	<div class="max-w-4xl"><ErrorAlert message={restoreError} /></div>
{/if}

<FormDialog
	bind:open={deceasedOpen}
	title={m.deceased_record()}
	description={m.deceased_description()}
	submitLabel={m.deceased_record()}
	onsubmit={recordDeceased}
>
	<Field.Field>
		<Field.FieldLabel for="deceased-on">{m.deceased_date()}</Field.FieldLabel>
		<Input id="deceased-on" type="date" required bind:value={deceasedOn} />
	</Field.Field>
</FormDialog>

{#if p.deleted_at}
	<Alert.Root class="max-w-4xl">
		<Trash2Icon />
		<Alert.Title>{m.person_in_trash()}</Alert.Title>
		<Alert.Description class="flex flex-col items-start gap-2">
			{m.person_in_trash_description()}
			{#if restoreError}<ErrorAlert message={restoreError} />{/if}
			<Button size="sm" onclick={restore}>{m.trash_restore()}</Button>
		</Alert.Description>
	</Alert.Root>
{/if}

<FormDialog
	bind:open={confirmDelete}
	title={m.person_trash_confirm({ name: `${p.first_name} ${p.last_name}` })}
	description={m.person_trash_description()}
	submitLabel={m.person_trash()}
	destructive
	onsubmit={moveToTrash}
/>

<div class="grid max-w-4xl gap-4 md:grid-cols-2">
	<Card.Root>
		<Card.Header><Card.Title><h2>{m.person_section_identity()}</h2></Card.Title></Card.Header>
		<Card.Content>
			<dl class="grid grid-cols-[auto_1fr] gap-x-4 gap-y-2 text-sm">
				<dt class="text-muted-foreground">{m.people_tax_code()}</dt>
				<dd class="flex flex-wrap items-center gap-2">
					<span class="font-mono">{p.tax_code ?? '—'}</span>
					{#if p.tax_code_status === 'to_verify'}
						<Badge variant="destructive">{m.person_tax_code_to_verify()}</Badge>
					{/if}
				</dd>
				<dt class="text-muted-foreground">{m.person_birth_date()}</dt>
				<dd>{p.birth_date ? date(p.birth_date) : '—'}</dd>
				<dt class="text-muted-foreground">{m.person_birth_place()}</dt>
				<dd>
					{[
						p.birth_place,
						p.birth_country && p.birth_country !== 'IT' && countryName(p.birth_country)
					]
						.filter(Boolean)
						.join(', ') || '—'}
				</dd>
				<dt class="text-muted-foreground">{m.person_citizenship()}</dt>
				<dd>{countryName(p.citizenship) || '—'}</dd>
			</dl>
		</Card.Content>
	</Card.Root>

	<Card.Root>
		<Card.Header><Card.Title><h2>{m.person_section_contacts()}</h2></Card.Title></Card.Header>
		<Card.Content>
			<dl class="grid grid-cols-[auto_1fr] gap-x-4 gap-y-2 text-sm">
				<dt class="text-muted-foreground">{m.login_email()}</dt>
				<dd class="break-all">
					{#if p.email}<a class="underline-offset-4 hover:underline" href="mailto:{p.email}"
							>{p.email}</a
						>{#if p.email_suppressed}
							<Badge variant="destructive" class="ml-1" title={m.person_email_suppressed_hint()}>
								{m.person_email_suppressed()}
							</Badge>
						{/if}{:else}—{/if}
				</dd>
				<dt class="text-muted-foreground">{m.person_phone()}</dt>
				<dd>
					{#if p.phone}<a class="underline-offset-4 hover:underline" href="tel:{p.phone}"
							>{p.phone}</a
						>{:else}—{/if}
				</dd>
				<dt class="text-muted-foreground">{m.person_section_address()}</dt>
				<dd>
					{address || '—'}{#if p.country !== 'IT'}<br />{countryName(p.country)}{/if}
				</dd>
			</dl>
		</Card.Content>
	</Card.Root>
	<div class="md:col-span-2">
		<ContactPointsCard owner={{ person_id: p.id }} points={data.points} />
	</div>
	<div class="md:col-span-2">
		<DocumentsCard personId={p.id} documents={data.documents} />
		<IssuedCard personId={p.id} issued={data.issued} />
		<GroupsCard groups={data.standingGroups} />
		<CardsCard cards={data.cards} />
		<ConsentsCard personId={p.id} consents={data.consents} kinds={data.kinds} />
		<ChargesCard
			person={p.id}
			charges={data.charges}
			payments={data.payments}
			credit={data.credit}
			payers={[
				{ id: p.id, name: `${p.first_name} ${p.last_name}` },
				...data.family.guardians
					.filter((g) => g.can_pay && !g.valid_to)
					.map((g) => ({ id: g.person_id, name: `${g.first_name} ${g.last_name}` }))
			]}
		/>
		<TaxSummaryCard person={p.id} />
		<LoansCard person={p.id} />
		<PayeeCard person={p.id} />
	</div>
	{#each data.groups.filter((g) => g.fields.some((f) => f.active)) as group (group.id)}
		<CustomFieldsCard personId={p.id} {group} custom={data.custom} lists={data.lists} />
	{/each}
	<div class="md:col-span-2">
		<FamilyCard person={p} family={data.family} />
	</div>
	<div class="md:col-span-2">
		<RelationshipsCard
			person={p}
			relationships={data.relationships}
			guardians={data.family.guardians}
			fieldGroups={data.relationshipFields}
			lists={data.lists}
		/>
	</div>
	<div class="md:col-span-2">
		<RelationsCard person={p} relations={data.relations} />
	</div>
	<div class="md:col-span-2">
		<AccessCard person={p} access={data.access} />
	</div>
	{#if data.tasks}
		<div class="md:col-span-2">
			<TasksCard person={{ id: p.id, name: `${p.first_name} ${p.last_name}` }} tasks={data.tasks} />
		</div>
	{/if}
	<div class="md:col-span-2">
		<TimelineCard
			personId={p.id}
			personName={`${p.first_name} ${p.last_name}`}
			items={data.timeline}
		/>
	</div>
	<div class="md:col-span-2">
		<PrivacyCard person={p} />
	</div>
</div>
