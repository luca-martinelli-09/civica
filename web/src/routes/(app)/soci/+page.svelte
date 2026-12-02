<script lang="ts">
	import ExportLink from '#lib/components/app/export-link.svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import CircleCheckIcon from '@lucide/svelte/icons/circle-check';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import CardDialog from '#lib/components/person/card-dialog.svelte';
	import PersonPicker from '#lib/components/person/person-picker.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Empty from '#lib/components/ui/empty/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { Switch } from '#lib/components/ui/switch/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import ApplicationsCard from './applications-card.svelte';
	import CouncilCard from './council-card.svelte';
	import MemberSheet from './member-sheet.svelte';
	import { categoryName } from '#lib/membership.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	const date = (iso: string | null | undefined) =>
		iso ? new Date(iso).toLocaleDateString(getLocale()) : '—';
	const entityName = (id: string) => data.entities.find((e) => e.id === id)?.name ?? '';

	let selected = $state<string | null>(null);
	let open = $state(false);
	let person = $state<Schemas['PersonRow'] | null>(null);
	let form = $state({ type: '', category: '', admitted_on: '', admission_ref: '' });
	const chosen = $derived(data.types.find((t) => t.id === form.type));

	function admit() {
		const first = data.types.find((t) => t.active);
		person = null;
		form = {
			type: first?.id ?? '',
			category: first?.categories[0]?.code ?? '',
			admitted_on: new Date().toISOString().slice(0, 10),
			admission_ref: ''
		};
		open = true;
	}

	const save = () =>
		api('/memberships', {
			method: 'POST',
			body: {
				legal_entity_id: chosen?.legal_entity_id ?? '',
				person_id: person?.id ?? '',
				membership_type_id: form.type,
				category: form.category,
				admitted_on: form.admitted_on,
				admission_ref: form.admission_ref || null
			} satisfies Schemas['AdmitInput']
		});

	// azioni in blocco sui soci spuntati
	let picked = $state<string[]>([]);
	const pickedMembers = $derived(data.members.filter((s) => picked.includes(s.id)));
	const allPicked = $derived(data.members.length > 0 && picked.length === data.members.length);
	let notice = $state<string | null>(null);
	let renewOpen = $state(false);
	let paidOn = $state('');
	let cardOpen = $state(false);

	async function renew() {
		const outcome = await api<Schemas['RenewalOutcome']>('/memberships/renewal', {
			method: 'POST',
			body: { membership_ids: picked, paid_on: paidOn } satisfies Schemas['Renewal']
		});
		notice = m.bulk_renewed({ renewed: outcome.renewed, skipped: outcome.skipped.length });
		picked = [];
	}

	function toggleEnded(on: boolean) {
		const url = resolve('/(app)/soci');
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- url viene da resolve()
		goto(on ? `${url}?cessati=1` : url, { reset: false });
	}
</script>

<svelte:head><title>{m.members_title()} · {m.app_name()}</title></svelte:head>

<header class="flex flex-wrap items-end justify-between gap-3">
	<div class="flex flex-col gap-1">
		<h1 class="text-[28px] leading-tight font-[650] tracking-[-0.02em]">{m.members_title()}</h1>
		<p class="max-w-2xl text-muted-foreground">{m.members_description()}</p>
	</div>
	<Button onclick={admit} disabled={data.types.length === 0}>
		<PlusIcon data-icon="inline-start" />
		{m.members_admit()}
	</Button>
</header>

<div class="flex max-w-4xl flex-col gap-4">
	<ApplicationsCard applications={data.applications} types={data.types} />
	<CouncilCard
		toRatify={data.toRatify}
		lapsing={data.lapsing}
		comingOfAge={data.comingOfAge}
		types={data.types}
		onopen={(id) => (selected = id)}
	/>
</div>

<div class="flex flex-wrap items-center gap-x-6 gap-y-2">
	{#each data.entities as e (e.id)}
		<ExportLink
			list="members_book"
			params={{ legal_entity_id: e.id }}
			label={`${m.members_book()}${data.entities.length > 1 ? ` · ${e.name}` : ''}`}
		/>
	{/each}
</div>

<Field.Field orientation="horizontal" class="w-fit">
	<Switch id="members-ended" checked={data.ended} onCheckedChange={toggleEnded} />
	<Field.FieldLabel for="members-ended" class="font-normal"
		>{m.members_show_ended()}</Field.FieldLabel
	>
</Field.Field>

{#if notice}
	<Alert.Root class="max-w-4xl">
		<CircleCheckIcon />
		<Alert.Title>{notice}</Alert.Title>
	</Alert.Root>
{/if}

{#if picked.length > 0}
	<div class="flex flex-wrap items-center gap-3 rounded-md border bg-muted/50 px-3 py-2">
		<span class="text-sm font-medium">{m.bulk_selected({ count: picked.length })}</span>
		<Button
			size="sm"
			onclick={() => ((paidOn = new Date().toISOString().slice(0, 10)), (renewOpen = true))}
		>
			{m.bulk_renew()}
		</Button>
		<Button
			size="sm"
			variant="outline"
			disabled={data.bodies.length === 0}
			onclick={() => (cardOpen = true)}
		>
			{m.bulk_card()}
		</Button>
	</div>
{/if}

{#if data.members.length === 0}
	<Empty.Root>
		<Empty.Header>
			<Empty.Title>{m.members_empty()}</Empty.Title>
			{#if data.types.length === 0}<Empty.Description>{m.members_no_types()}</Empty.Description
				>{/if}
		</Empty.Header>
	</Empty.Root>
{:else}
	<Card.Root class="py-0">
		<Table.Root>
			<Table.Header>
				<Table.Row>
					<Table.Head class="w-10">
						<Checkbox
							aria-label={m.bulk_select_all()}
							checked={allPicked}
							onCheckedChange={(v) => (picked = v ? data.members.map((s) => s.id) : [])}
						/>
					</Table.Head>
					<Table.Head class="w-14">{m.members_number()}</Table.Head>
					<Table.Head>{m.members_name()}</Table.Head>
					<Table.Head>{m.members_category()}</Table.Head>
					<Table.Head>{m.members_status()}</Table.Head>
					<Table.Head>{m.members_covered()}</Table.Head>
					{#if data.entities.length > 1}<Table.Head>{m.members_entity()}</Table.Head>{/if}
				</Table.Row>
			</Table.Header>
			<Table.Body>
				{#each data.members as s (s.id)}
					<Table.Row>
						<Table.Cell>
							<Checkbox
								aria-label={m.bulk_select({ name: `${s.first_name} ${s.last_name}` })}
								checked={picked.includes(s.id)}
								onCheckedChange={(v) =>
									(picked = v ? [...picked, s.id] : picked.filter((x) => x !== s.id))}
							/>
						</Table.Cell>
						<Table.Cell class="font-mono">{s.member_number}</Table.Cell>
						<Table.Cell>
							<button
								type="button"
								class="font-medium hover:underline"
								onclick={() => (selected = s.id)}
							>
								{s.last_name}
								{s.first_name}
							</button>
							{#if s.ended_on}
								<span class="block text-xs text-muted-foreground">
									{m.members_ended({ date: date(s.ended_on) })}
								</span>
							{/if}
						</Table.Cell>
						<Table.Cell>{categoryName(data.types, s.category, s.membership_type_id)}</Table.Cell>
						<Table.Cell>
							{#if s.status_code}
								<Badge variant={s.counts_as_member ? 'secondary' : 'outline'}>
									{s.status_label ?? s.status_code}
								</Badge>
								{#if s.status_is_manual}
									<span class="text-xs text-muted-foreground">{m.members_manual()}</span>
								{/if}
							{:else}
								<span class="text-muted-foreground">{m.members_no_status()}</span>
							{/if}
						</Table.Cell>
						<Table.Cell>{date(s.covered_until)}</Table.Cell>
						{#if data.entities.length > 1}<Table.Cell>{entityName(s.legal_entity_id)}</Table.Cell
							>{/if}
					</Table.Row>
				{/each}
			</Table.Body>
		</Table.Root>
	</Card.Root>
{/if}

<MemberSheet bind:id={selected} types={data.types} />

<FormDialog
	bind:open={renewOpen}
	title={m.bulk_renew_title({ count: picked.length })}
	onsubmit={renew}
>
	<Field.Field>
		<Field.FieldLabel for="renew-paid-on">{m.members_paid_on()}</Field.FieldLabel>
		<Input id="renew-paid-on" type="date" required bind:value={paidOn} />
	</Field.Field>
</FormDialog>

<CardDialog
	bind:open={cardOpen}
	bodies={data.bodies}
	personIds={[...new Set(pickedMembers.map((s) => s.person_id))]}
	title={m.bulk_card_title({ count: pickedMembers.length })}
	ondone={(o) => (
		(notice = m.cards_created({ created: o.created, skipped: o.skipped.length })),
		(picked = [])
	)}
/>

<FormDialog bind:open title={m.members_admit()} onsubmit={save}>
	<Field.FieldGroup>
		<PersonPicker id="admit-person" label={m.members_person()} bind:person />
		<Field.Field>
			<Field.FieldLabel for="admit-type">{m.members_type()}</Field.FieldLabel>
			<Choice
				id="admit-type"
				items={data.types
					.filter((t) => t.active)
					.map((t) => ({
						value: t.id,
						label:
							data.entities.length > 1 ? `${t.name} · ${entityName(t.legal_entity_id)}` : t.name
					}))}
				bind:value={form.type}
				onchange={() => (form.category = chosen?.categories[0]?.code ?? '')}
			/>
		</Field.Field>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="admit-category">{m.members_category()}</Field.FieldLabel>
				{#if chosen?.categories.length}
					<Choice
						id="admit-category"
						items={chosen.categories.map((c) => ({ value: c.code, label: c.name }))}
						bind:value={form.category}
					/>
				{:else}
					<Input id="admit-category" required bind:value={form.category} />
				{/if}
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="admit-date">{m.members_admitted_on()}</Field.FieldLabel>
				<Input id="admit-date" type="date" required bind:value={form.admitted_on} />
			</Field.Field>
		</div>
		<Field.Field>
			<Field.FieldLabel for="admit-ref">{m.members_ref()}</Field.FieldLabel>
			<Input id="admit-ref" bind:value={form.admission_ref} />
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>
