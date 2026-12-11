<script lang="ts">
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, type Schemas } from '#lib/api.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import PersonPicker from '#lib/components/person/person-picker.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import SwitchField from '#lib/components/app/switch-field.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { longDate as day } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import { slug } from '#lib/slug.js';
	import GrantsDialog from './grants-dialog.svelte';
	import WarningsCard from './warnings-card.svelte';
	import type { PageProps } from './$types';

	/** Organi dell'ente con le cariche in corso e lo storico; le adunanze stanno su un libro a parte. */
	let { data }: PageProps = $props();

	const typeName = (code: string) =>
		data.catalog.body_types.find((t) => t.code === code)?.name ?? code;

	// organo
	let bodyOpen = $state(false);
	let grantsOpen = $state(false);
	let body = $state({ name: '', type: 'board', entity: '' });
	function newBody() {
		body = { name: '', type: 'board', entity: data.structure.legal_entities[0]?.id ?? '' };
		bodyOpen = true;
	}
	const saveBody = () =>
		api('/bodies', {
			method: 'PUT',
			body: {
				code: slug(body.name),
				name: body.name,
				body_type: body.type,
				legal_entity_id: body.entity
			} satisfies Schemas['BodyInput']
		});

	// nomina
	let officeOpen = $state(false);
	let office = $state({
		body: '',
		role: '',
		from: '',
		until: '',
		by: '',
		euros: null as number | null
	});
	let person = $state<Schemas['PersonRow'] | null>(null);
	const appoint = () =>
		api('/offices', {
			method: 'POST',
			body: {
				body_id: office.body,
				person_id: person?.id ?? '',
				role: office.role,
				starts_on: office.from || null,
				term_ends_on: office.until || null,
				appointed_by: office.by || null,
				compensation_cents: office.euros == null ? null : Math.round(office.euros * 100)
			} satisfies Schemas['OfficeInput']
		});
	async function publish(id: string, published: boolean) {
		await api(`/bodies/${id}/published`, {
			method: 'PUT',
			body: { published } satisfies Schemas['BodyPublished']
		});
		await invalidateAll();
	}
	// fine della carica: resta nello storico dell'organo
	let ending = $state<Schemas['Office'] | null>(null);
	let endOpen = $state(false);
	let end = $state({ on: '', reason: '' });
	const endOffice = () =>
		api(`/offices/${ending!.id}/end`, {
			method: 'POST',
			body: { ended_on: end.on, end_reason: end.reason || null } satisfies Schemas['OfficeEnd']
		});
	const pastColumns: Column<Schemas['Office']>[] = [
		{ label: m.gov_person(), cell: officePerson, primary: true },
		{ label: m.gov_role(), cell: officeRole },
		{ label: m.ms_col_period(), cell: pastPeriod },
		{ label: m.enrollments_reason(), cell: pastReason, has: (o) => !!o.end_reason },
		{ label: m.gov_appointed_by(), cell: officeBy, from: 'xl', has: (o) => !!o.appointed_by }
	];
	const officeColumns: Column<Schemas['Office']>[] = [
		{ label: m.gov_person(), cell: officePerson, primary: true },
		{ label: m.gov_role(), cell: officeRole },
		{ label: m.gov_from(), cell: officeFrom, from: 'lg' },
		{ label: m.gov_term_ends(), cell: officeUntil, from: 'lg', has: (o) => !!o.term_ends_on },
		{
			label: m.gov_compensation(),
			cell: officePay,
			from: 'xl',
			right: true,
			has: (o) => o.compensation_cents != null
		},
		{ label: m.gov_appointed_by(), cell: officeBy, from: 'xl', has: (o) => !!o.appointed_by }
	];
</script>

{#snippet officePerson(o: Schemas['Office'])}
	<a
		class="font-medium underline-offset-2 hover:underline"
		href={resolve('/(app)/persone/[id]', { id: o.person_id })}>{o.person_name}</a
	>
{/snippet}
{#snippet officeRole(o: Schemas['Office'])}{o.role_label}{/snippet}
{#snippet officeFrom(o: Schemas['Office'])}{day(o.starts_on)}{/snippet}
{#snippet officeUntil(o: Schemas['Office'])}{o.term_ends_on ? day(o.term_ends_on) : ''}{/snippet}
{#snippet officePay(o: Schemas['Office'])}
	{o.compensation_cents ? money(o.compensation_cents) : m.transparency_office_free()}
{/snippet}
{#snippet officeBy(o: Schemas['Office'])}{o.appointed_by ?? ''}{/snippet}
{#snippet pastPeriod(o: Schemas['Office'])}
	{day(o.starts_on)} – {o.ended_on ? day(o.ended_on) : ''}
{/snippet}
{#snippet pastReason(o: Schemas['Office'])}{o.end_reason ?? ''}{/snippet}
{#snippet newBodyAction()}
	<Button size="sm" variant="outline" onclick={newBody}>{m.gov_new_body()}</Button>
{/snippet}
{#snippet officeMenu(o: Schemas['Office'])}
	<RowMenu
		name={o.person_name}
		actions={[
			{
				label: m.gov_end_office(),
				onselect: () => (
					(ending = o),
					(end = { on: new Date().toLocaleDateString('sv'), reason: '' }),
					(endOpen = true)
				)
			}
		]}
	/>
{/snippet}

<svelte:head><title>{m.gov_title()} · {m.app_name()}</title></svelte:head>

<PageHeader title={m.gov_title()} description={m.gov_description()}>
	{#if data.roles.length}
		<Button variant="ghost" onclick={() => (grantsOpen = true)}>{m.gov_grants()}</Button>
	{/if}
	<Button variant="outline" onclick={newBody}>{m.gov_new_body()}</Button>
</PageHeader>

<WarningsCard warnings={data.warnings} />

<div class="grid items-start gap-4 xl:grid-cols-2">
	{#each data.bodies as b (b.id)}
		<Card.Root>
			<Card.Header>
				<Card.Title><h2>{b.name}</h2></Card.Title>
				<Card.Description>{typeName(b.body_type)}</Card.Description>
				<Card.Action>
					<Button
						size="sm"
						variant="outline"
						onclick={() => (
							(office = {
								body: b.id,
								role: data.catalog.roles[0]?.code ?? '',
								from: '',
								until: '',
								by: '',
								euros: null
							}),
							(person = null),
							(officeOpen = true)
						)}
					>
						{m.gov_appoint()}
					</Button>
				</Card.Action>
			</Card.Header>
			<Card.Content class="flex flex-col gap-4">
				<SwitchField
					id="published-{b.id}"
					label={m.gov_published()}
					checked={b.published}
					onchange={(on) => publish(b.id, on)}
				/>
				{#if b.offices.length === 0}
					<EmptyState compact title={m.gov_no_offices()} />
				{:else}
					<DataTable
						rows={b.offices}
						key={(o) => o.id}
						name={(o) => o.person_name}
						label={b.name}
						columns={officeColumns}
						menu={officeMenu}
					/>
				{/if}
				{#if b.past_offices.length}
					<details class="text-sm">
						<summary class="cursor-pointer font-medium"
							>{m.gov_history({ count: b.past_offices.length })}</summary
						>
						<div class="mt-2">
							<DataTable
								rows={b.past_offices}
								key={(o) => o.id}
								name={(o) => o.person_name}
								label={m.gov_history({ count: b.past_offices.length })}
								columns={pastColumns}
								muted={() => true}
							/>
						</div>
					</details>
				{/if}
			</Card.Content>
		</Card.Root>
	{:else}
		<div class="col-span-full">
			<EmptyState title={m.gov_no_bodies()} action={newBodyAction} />
		</div>
	{/each}
</div>

<FormDialog bind:open={bodyOpen} title={m.gov_new_body()} onsubmit={saveBody}>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="b-name">{m.gov_body_name()}</Field.FieldLabel>
			<Input id="b-name" required bind:value={body.name} />
		</Field.Field>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="b-type">{m.gov_body_type()}</Field.FieldLabel>
				<Choice
					id="b-type"
					items={data.catalog.body_types.map((t) => ({ value: t.code, label: t.name }))}
					bind:value={body.type}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="b-entity">{m.gov_entity()}</Field.FieldLabel>
				<Choice
					id="b-entity"
					items={data.structure.legal_entities.map((e) => ({ value: e.id, label: e.name }))}
					bind:value={body.entity}
				/>
			</Field.Field>
		</div>
	</Field.FieldGroup>
</FormDialog>

<FormDialog bind:open={officeOpen} title={m.gov_appoint()} onsubmit={appoint}>
	<Field.FieldGroup>
		<PersonPicker id="o-person" label={m.gov_person()} bind:person />
		<div class="grid gap-4 sm:grid-cols-3">
			<Field.Field>
				<Field.FieldLabel for="o-role">{m.gov_role()}</Field.FieldLabel>
				<Choice
					id="o-role"
					items={data.catalog.roles.map((r) => ({ value: r.code, label: r.label }))}
					bind:value={office.role}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="o-from">{m.gov_from()}</Field.FieldLabel>
				<DatePicker id="o-from" bind:value={office.from} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="o-until">{m.gov_term_ends()}</Field.FieldLabel>
				<DatePicker id="o-until" bind:value={office.until} />
			</Field.Field>
		</div>
		<Field.Field>
			<Field.FieldLabel for="o-by">{m.gov_appointed_by()}</Field.FieldLabel>
			<Input id="o-by" maxlength={200} bind:value={office.by} />
			<Field.FieldDescription>{m.gov_appointed_by_hint()}</Field.FieldDescription>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="o-pay">{m.gov_compensation()}</Field.FieldLabel>
			<Input id="o-pay" type="number" min="0" step="0.01" bind:value={office.euros} />
			<Field.FieldDescription>{m.gov_compensation_hint()}</Field.FieldDescription>
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>

<FormDialog
	bind:open={endOpen}
	title={ending ? m.gov_end_title({ name: ending.person_name, role: ending.role_label }) : ''}
	submitLabel={m.gov_end_office()}
	onsubmit={endOffice}
>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="e-on">{m.gov_ended_on()}</Field.FieldLabel>
			<DatePicker id="e-on" required bind:value={end.on} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="e-reason">{m.enrollments_reason()}</Field.FieldLabel>
			<Input id="e-reason" maxlength={200} bind:value={end.reason} />
			<Field.FieldDescription>{m.gov_end_reason_hint()}</Field.FieldDescription>
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>

<GrantsDialog bind:open={grantsOpen} offices={data.catalog.roles} roles={data.roles} />
