<script lang="ts">
	import FileDownIcon from '@lucide/svelte/icons/file-down';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import PersonPicker from '#lib/components/person/person-picker.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import * as Table from '#lib/components/ui/table/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import Records from './records.svelte';
	import type { PageProps } from './$types';

	/** Collaboratori: incarichi, lettere, compensi dal registro e bonifici. */
	let { data }: PageProps = $props();

	let error = $state<string | null>(null);
	const failed = (e: unknown) =>
		e instanceof ApiError ? [e.message, e.detail].filter(Boolean).join(' · ') : m.error_internal();
	const day = (d: string) => new Date(d).toLocaleDateString(getLocale(), { dateStyle: 'medium' });
	const classes: [string, () => string][] = [
		['sport_work', m.staff_sport_work],
		['volunteer', m.staff_volunteer],
		['occasional', m.staff_occasional],
		['employee', m.staff_employee],
		['vat', m.staff_vat]
	];
	const classLabel = (c: string) => classes.find(([k]) => k === c)?.[1]() ?? c;
	type Rate = { kind?: string; amount_cents?: number } | null;
	const rateLabel = (r: Rate) =>
		!r?.kind
			? '—'
			: `${money(r.amount_cents ?? 0)} ${r.kind === 'hourly' ? m.staff_per_hour() : r.kind === 'per_lesson' ? m.staff_per_lesson() : m.staff_flat()}`;

	// incarico
	let open = $state(false);
	let person = $state<Schemas['PersonRow'] | null>(null);
	let form = $state({
		section: '',
		class: 'sport_work',
		role: '',
		from: '',
		to: '',
		kind: 'hourly',
		euros: 0
	});
	function startNew() {
		person = null;
		form = {
			section: data.structure.units[0]?.id ?? '',
			class: 'sport_work',
			role: data.roles[0]?.code ?? '',
			from: new Date().toLocaleDateString('sv'),
			to: '',
			kind: 'hourly',
			euros: 0
		};
		open = true;
	}
	const create = () =>
		api('/engagements', {
			method: 'POST',
			body: {
				person_id: person?.id ?? '',
				section_id: form.section,
				classification: form.class,
				role: form.role,
				valid_from: form.from,
				valid_to: form.to || null,
				rate: (form.kind
					? { kind: form.kind, amount_cents: Math.round(form.euros * 100) }
					: null) as Schemas['EngagementInput']['rate'],
				note: null
			} satisfies Schemas['EngagementInput']
		});
	async function letter(e: Schemas['Engagement']) {
		error = null;
		try {
			await api(`/engagements/${e.id}/letter`, { method: 'POST' });
			await invalidateAll();
		} catch (err) {
			error = failed(err);
		}
	}

	// compenso
	let payOpen = $state(false);
	let paying = $state<Schemas['Engagement'] | null>(null);
	let period = $state({ from: '', to: '', euros: null as number | null });
	let preview = $state<Schemas['CompensationPreview'] | null>(null);
	function startPay(e: Schemas['Engagement']) {
		const now = new Date();
		const first = new Date(now.getFullYear(), now.getMonth() - 1, 1);
		const last = new Date(now.getFullYear(), now.getMonth(), 0);
		paying = e;
		period = {
			from: first.toLocaleDateString('sv'),
			to: last.toLocaleDateString('sv'),
			euros: null
		};
		preview = null;
		payOpen = true;
	}
	$effect(() => {
		if (!paying || !period.from || !period.to) return;
		api<Schemas['CompensationPreview']>(
			`/engagements/${paying.id}/compensation-preview?${new URLSearchParams({ from: period.from, to: period.to })}`
		)
			.then((p) => (preview = p))
			.catch(() => (preview = null));
	});
	const compensate = () =>
		api(`/engagements/${paying!.id}/compensations`, {
			method: 'POST',
			body: {
				period_start: period.from,
				period_end: period.to,
				amount_cents: period.euros != null ? Math.round(period.euros * 100) : null
			} satisfies Schemas['CompensationInput']
		});

	// distinta
	let batchOpen = $state(false);
	let batch = $state({ entity: '', date: '' });
	let made = $state<Schemas['Payout'] | null>(null);
	const prepare = async () => {
		made = await api<Schemas['Payout']>('/payout-batches', {
			method: 'POST',
			body: {
				legal_entity_id: batch.entity,
				execution_date: batch.date
			} satisfies Schemas['PayoutInput']
		});
	};
	const reasons: Record<string, () => string> = {
		no_iban: m.staff_no_iban,
		not_verified: m.staff_not_verified
	};
</script>

<svelte:head><title>{m.staff_title()} · {m.app_name()}</title></svelte:head>

<header class="flex flex-wrap items-end justify-between gap-3">
	<div class="flex flex-col gap-1">
		<h1 class="text-[28px] leading-tight font-[650] tracking-[-0.02em]">{m.staff_title()}</h1>
		<p class="max-w-2xl text-muted-foreground">{m.staff_description()}</p>
	</div>
	<Button onclick={startNew}>
		<PlusIcon data-icon="inline-start" />
		{m.staff_new()}
	</Button>
</header>

{#if error}<ErrorAlert message={error} />{/if}

<div class="flex max-w-6xl flex-col gap-4">
	<Card.Root>
		<Card.Header><Card.Title><h2>{m.staff_engagements()}</h2></Card.Title></Card.Header>
		<Card.Content>
			{#if data.engagements.length === 0}
				<p class="text-sm text-muted-foreground">{m.staff_none()}</p>
			{:else}
				<Table.Root>
					<Table.Header>
						<Table.Row>
							<Table.Head>{m.gov_person()}</Table.Head>
							<Table.Head>{m.staff_role()}</Table.Head>
							<Table.Head>{m.staff_period()}</Table.Head>
							<Table.Head>{m.staff_rate()}</Table.Head>
							<Table.Head>{m.staff_letter()}</Table.Head>
							<Table.Head></Table.Head>
						</Table.Row>
					</Table.Header>
					<Table.Body>
						{#each data.engagements as e (e.id)}
							<Table.Row>
								<Table.Cell>
									<a
										class="underline-offset-2 hover:underline"
										href={resolve('/(app)/persone/[id]', { id: e.person_id })}>{e.person_name}</a
									>
								</Table.Cell>
								<Table.Cell>
									<span class="flex flex-col">
										<span>{e.role_label}</span>
										<span class="text-xs text-muted-foreground"
											>{classLabel(e.classification)} · {e.section_name}</span
										>
									</span>
								</Table.Cell>
								<Table.Cell
									>{day(e.valid_from)}{e.valid_to ? ` – ${day(e.valid_to)}` : ''}</Table.Cell
								>
								<Table.Cell>{rateLabel(e.rate as Rate)}</Table.Cell>
								<Table.Cell>
									{#if e.letter_acknowledged_at}
										<Badge variant="secondary">{m.staff_letter_read()}</Badge>
									{:else if e.letter_document_id}
										<Badge variant="outline">{m.staff_letter_sent()}</Badge>
									{:else}
										<Button size="sm" variant="ghost" onclick={() => letter(e)}
											>{m.staff_letter_issue()}</Button
										>
									{/if}
								</Table.Cell>
								<Table.Cell class="text-right">
									<Button size="sm" variant="outline" onclick={() => startPay(e)}
										>{m.staff_compensate()}</Button
									>
								</Table.Cell>
							</Table.Row>
						{/each}
					</Table.Body>
				</Table.Root>
			{/if}
		</Card.Content>
	</Card.Root>

	<Card.Root>
		<Card.Header>
			<Card.Title><h2>{m.staff_unpaid()}</h2></Card.Title>
			{#if data.batches}
				<Card.Action>
					<Button
						size="sm"
						disabled={!data.unpaid.length}
						onclick={() => (
							(batch = {
								entity: data.structure.legal_entities[0]?.id ?? '',
								date: new Date().toLocaleDateString('sv')
							}),
							(made = null),
							(batchOpen = true)
						)}
					>
						{m.staff_prepare_batch()}
					</Button>
				</Card.Action>
			{/if}
		</Card.Header>
		<Card.Content>
			{#if made}
				<div class="flex flex-col gap-1 text-sm" role="status">
					<span
						>{m.staff_batch_done({
							count: made.included.length,
							total: money(made.total_cents)
						})}</span
					>
					{#each made.excluded as x (x.person_name + x.amount_cents)}
						<span class="text-destructive"
							>{x.person_name} · {money(x.amount_cents)} · {reasons[x.reason ?? '']?.()}</span
						>
					{/each}
				</div>
			{/if}
			{#if data.unpaid.length === 0}
				<p class="text-sm text-muted-foreground">{m.staff_nothing_unpaid()}</p>
			{:else}
				<ul class="flex flex-col divide-y text-sm">
					{#each data.unpaid as c (c.id)}
						<li class="flex justify-between gap-2 py-1.5">
							<span>{c.person_name} · {day(c.period_start)} – {day(c.period_end)}</span>
							<span class="tabular-nums">{money(c.amount_cents)}</span>
						</li>
					{/each}
				</ul>
			{/if}
			{#if data.batches?.length}
				<h3 class="mt-4 mb-1 text-sm font-semibold">{m.staff_batches()}</h3>
				<ul class="flex flex-col divide-y text-sm">
					{#each data.batches as b (b.id)}
						<li class="flex flex-wrap items-center justify-between gap-2 py-1.5">
							<span
								>{day(b.execution_date)} · {m.staff_transfers({ count: b.transfers })} · {money(
									b.total_cents
								)}</span
							>
							<Button size="sm" variant="ghost" href={`/api/payout-batches/${b.id}/xml`} download>
								<FileDownIcon data-icon="inline-start" />
								XML
							</Button>
						</li>
					{/each}
				</ul>
			{/if}
		</Card.Content>
	</Card.Root>
</div>

<Records
	year={data.year}
	thresholds={data.thresholds}
	claims={data.claims}
	policies={data.policies}
	coverage={data.coverage}
	entities={data.structure.legal_entities}
/>

<FormDialog bind:open title={m.staff_new()} onsubmit={create}>
	<Field.FieldGroup>
		<PersonPicker id="st-person" label={m.gov_person()} bind:person />
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="st-role">{m.staff_role()}</Field.FieldLabel>
				<Choice
					id="st-role"
					items={data.roles.map((r) => ({ value: r.code, label: r.label }))}
					bind:value={form.role}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="st-class">{m.staff_classification()}</Field.FieldLabel>
				<Choice
					id="st-class"
					items={classes.map(([value, label]) => ({ value, label: label() }))}
					bind:value={form.class}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="st-section">{m.spaces_section()}</Field.FieldLabel>
				<Choice
					id="st-section"
					items={data.structure.units.map((u) => ({ value: u.id, label: u.name }))}
					bind:value={form.section}
				/>
			</Field.Field>
			<div class="grid grid-cols-2 gap-2">
				<Field.Field>
					<Field.FieldLabel for="st-from">{m.gov_from()}</Field.FieldLabel>
					<Input id="st-from" type="date" required bind:value={form.from} />
				</Field.Field>
				<Field.Field>
					<Field.FieldLabel for="st-to">{m.staff_until()}</Field.FieldLabel>
					<Input id="st-to" type="date" bind:value={form.to} />
				</Field.Field>
			</div>
			<Field.Field>
				<Field.FieldLabel for="st-kind">{m.staff_rate()}</Field.FieldLabel>
				<Choice
					id="st-kind"
					items={[
						{ value: 'hourly', label: m.staff_per_hour() },
						{ value: 'per_lesson', label: m.staff_per_lesson() },
						{ value: 'flat', label: m.staff_flat() },
						{ value: '', label: m.staff_unpaid_role() }
					]}
					bind:value={form.kind}
				/>
			</Field.Field>
			{#if form.kind}
				<Field.Field>
					<Field.FieldLabel for="st-amount">{m.events_amount()} (€)</Field.FieldLabel>
					<Input id="st-amount" type="number" min="0" step="0.01" bind:value={form.euros} />
				</Field.Field>
			{/if}
		</div>
	</Field.FieldGroup>
</FormDialog>

<FormDialog
	bind:open={payOpen}
	title={m.staff_compensate()}
	description={paying?.person_name}
	onsubmit={compensate}
>
	<Field.FieldGroup>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="cp-from">{m.gov_from()}</Field.FieldLabel>
				<Input id="cp-from" type="date" required bind:value={period.from} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="cp-to">{m.staff_until()}</Field.FieldLabel>
				<Input id="cp-to" type="date" required bind:value={period.to} />
			</Field.Field>
		</div>
		{#if preview}
			<p class="text-sm" role="status">
				{m.staff_preview({
					lessons: preview.lessons,
					hours: (preview.minutes / 60).toFixed(1),
					amount: money(preview.amount_cents)
				})}
			</p>
		{/if}
		<Field.Field>
			<Field.FieldLabel for="cp-amount">{m.staff_amount_override()}</Field.FieldLabel>
			<Input id="cp-amount" type="number" min="0" step="0.01" bind:value={period.euros} />
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>

<FormDialog
	bind:open={batchOpen}
	title={m.staff_prepare_batch()}
	description={m.staff_batch_hint()}
	onsubmit={prepare}
>
	<Field.FieldGroup>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="pb-entity">{m.gov_entity()}</Field.FieldLabel>
				<Choice
					id="pb-entity"
					items={data.structure.legal_entities.map((e) => ({ value: e.id, label: e.name }))}
					bind:value={batch.entity}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="pb-date">{m.staff_execution()}</Field.FieldLabel>
				<Input id="pb-date" type="date" required bind:value={batch.date} />
			</Field.Field>
		</div>
	</Field.FieldGroup>
</FormDialog>
