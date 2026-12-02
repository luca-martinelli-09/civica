<script lang="ts">
	import { resolve } from '$app/paths';
	import ExternalLinkIcon from '@lucide/svelte/icons/external-link';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import Combobox, { type ComboItem } from '#lib/components/app/combobox.svelte';
	import { organizationItem, searchOrganizations } from '#lib/search.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import type { PageProps } from './$types';

	/** Pratiche: servizi a terzi, sponsor, patrocini, contributi pubblici (questi in trasparenza). */
	let { data }: PageProps = $props();

	const day = (d: string) => new Date(d).toLocaleDateString(getLocale(), { dateStyle: 'medium' });
	const stateLabels: Record<string, () => string> = {
		requested: m.practice_state_requested,
		confirmed: m.practice_state_confirmed,
		done: m.practice_state_done,
		paid: m.practice_state_paid,
		proposed: m.practice_state_proposed,
		signed: m.practice_state_signed,
		granted: m.practice_state_granted,
		denied: m.practice_state_denied,
		applied: m.practice_state_applied,
		reported: m.practice_state_reported
	};
	const stateLabel = (s: string) => stateLabels[s]?.() ?? s;

	let open = $state(false);
	let editing = $state<string | null>(null);
	type Form = {
		type: string;
		entity: string;
		organization: string;
		title: string;
		state: string;
		amount: number | null;
		due: string;
		receivedOn: string;
		received: number | null;
		published: boolean;
		note: string;
	};
	let orgPicked = $state<ComboItem | null>(null);
	let form = $state<Form>({
		type: '',
		entity: '',
		organization: '',
		title: '',
		state: '',
		amount: null,
		due: '',
		receivedOn: '',
		received: null,
		published: true,
		note: ''
	});
	const type = $derived(data.types.find((t) => t.id === form.type));
	function start(p: Schemas['Practice'] | null) {
		editing = p?.id ?? null;
		const first = data.types[0];
		form = p
			? {
					type: p.practice_type_id,
					entity: p.legal_entity_id,
					organization: p.organization_id ?? '',
					title: p.title,
					state: p.state,
					amount: p.amount_cents == null ? null : p.amount_cents / 100,
					due: p.due_on ?? '',
					receivedOn: p.received_on ?? '',
					received: p.received_cents == null ? null : p.received_cents / 100,
					published: p.published,
					note: p.note ?? ''
				}
			: {
					type: first?.id ?? '',
					entity: data.entities[0]?.id ?? '',
					organization: '',
					title: '',
					state: first?.states[0] ?? '',
					amount: null,
					due: '',
					receivedOn: '',
					received: null,
					published: true,
					note: ''
				};
		open = true;
	}
	const cents = (v: number | null) => (v == null ? null : Math.round(v * 100));
	const save = () => {
		const body = {
			practice_type_id: form.type,
			legal_entity_id: form.entity,
			organization_id: form.organization || null,
			title: form.title,
			state: type?.states.includes(form.state) ? form.state : null,
			amount_cents: cents(form.amount),
			due_on: form.due || null,
			received_on: form.receivedOn || null,
			received_cents: form.receivedOn ? (cents(form.received) ?? 0) : null,
			published: form.published,
			note: form.note || null
		} satisfies Schemas['PracticeInput'];
		return editing
			? api(`/practices/${editing}`, { method: 'PUT', body })
			: api('/practices', { method: 'POST', body });
	};
</script>

<svelte:head><title>{m.practice_title()} · {m.app_name()}</title></svelte:head>

<header class="flex flex-wrap items-end justify-between gap-3">
	<div class="flex flex-col gap-1">
		<h1 class="text-[28px] leading-tight font-[650] tracking-[-0.02em]">{m.practice_title()}</h1>
		<p class="max-w-2xl text-muted-foreground">{m.practice_description()}</p>
	</div>
	<div class="flex flex-wrap gap-2">
		<Button variant="outline" href={resolve('/trasparenza')} target="_blank">
			<ExternalLinkIcon data-icon="inline-start" />
			{m.practice_transparency()}
		</Button>
		<Button onclick={() => start(null)}>
			<PlusIcon data-icon="inline-start" />
			{m.practice_new()}
		</Button>
	</div>
</header>

<Card.Root>
	<Card.Content>
		{#if data.practices.length === 0}
			<p class="text-sm text-muted-foreground">{m.practice_none()}</p>
		{:else}
			<Table.Root>
				<Table.Header>
					<Table.Row>
						<Table.Head>{m.practice_subject()}</Table.Head>
						<Table.Head>{m.practice_counterpart()}</Table.Head>
						<Table.Head>{m.practice_state()}</Table.Head>
						<Table.Head class="text-right">{m.practice_amount()}</Table.Head>
						<Table.Head>{m.practice_received()}</Table.Head>
						<Table.Head><span class="sr-only">{m.edit()}</span></Table.Head>
					</Table.Row>
				</Table.Header>
				<Table.Body>
					{#each data.practices as p (p.id)}
						<Table.Row>
							<Table.Cell class="whitespace-normal">
								<span class="block font-medium">{p.title}</span>
								<span class="text-muted-foreground">
									{p.type_name}{p.due_on ? ` · ${m.practice_due({ date: day(p.due_on) })}` : ''}
								</span>
							</Table.Cell>
							<Table.Cell>{p.organization_name ?? '—'}</Table.Cell>
							<Table.Cell>
								<div class="flex flex-wrap gap-1">
									<Badge variant="secondary">{stateLabel(p.state)}</Badge>
									{#if p.public_grant && p.received_on}
										<Badge variant="outline">
											{p.published ? m.practice_published() : m.practice_not_published()}
										</Badge>
									{/if}
								</div>
							</Table.Cell>
							<Table.Cell class="text-right tabular-nums">
								{p.amount_cents == null ? '—' : money(p.amount_cents)}
							</Table.Cell>
							<Table.Cell class="tabular-nums">
								{p.received_on && p.received_cents != null
									? `${money(p.received_cents)} · ${day(p.received_on)}`
									: '—'}
							</Table.Cell>
							<Table.Cell class="text-right">
								<Button size="sm" variant="ghost" onclick={() => start(p)}>{m.edit()}</Button>
							</Table.Cell>
						</Table.Row>
					{/each}
				</Table.Body>
			</Table.Root>
		{/if}
	</Card.Content>
</Card.Root>

<FormDialog
	bind:open
	title={editing ? m.practice_edit() : m.practice_new()}
	description={type?.public_grant ? m.practice_grant_hint() : undefined}
	onsubmit={save}
>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="pr-title">{m.practice_subject()}</Field.FieldLabel>
			<Input id="pr-title" required bind:value={form.title} />
		</Field.Field>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="pr-type">{m.practice_type()}</Field.FieldLabel>
				<Choice
					id="pr-type"
					items={data.types.map((t) => ({ value: t.id, label: t.name }))}
					bind:value={form.type}
					onchange={() => (form.state = type?.states[0] ?? '')}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="pr-state">{m.practice_state()}</Field.FieldLabel>
				<Choice
					id="pr-state"
					items={(type?.states ?? []).map((s) => ({ value: s, label: stateLabel(s) }))}
					bind:value={form.state}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="pr-org">{m.practice_counterpart()}</Field.FieldLabel>
				<Combobox
					id="pr-org"
					search={searchOrganizations}
					bind:value={
						() => {
							const o = data.organizations.find((x) => x.id === form.organization);
							if (o) return organizationItem(o);
							return orgPicked?.value === form.organization ? orgPicked : null;
						},
						(item) => {
							orgPicked = item;
							form.organization = item?.value ?? '';
						}
					}
				/>
			</Field.Field>
			{#if data.entities.length > 1}
				<Field.Field>
					<Field.FieldLabel for="pr-entity">{m.ms_entity()}</Field.FieldLabel>
					<Choice
						id="pr-entity"
						items={data.entities.map((e) => ({ value: e.id, label: e.name }))}
						bind:value={form.entity}
					/>
				</Field.Field>
			{/if}
			<Field.Field>
				<Field.FieldLabel for="pr-amount">{m.practice_amount()}</Field.FieldLabel>
				<Input id="pr-amount" type="number" min="0" step="0.01" bind:value={form.amount} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="pr-due">{m.practice_due_on()}</Field.FieldLabel>
				<Input id="pr-due" type="date" bind:value={form.due} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="pr-received-on">{m.practice_received_on()}</Field.FieldLabel>
				<Input id="pr-received-on" type="date" bind:value={form.receivedOn} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="pr-received">{m.practice_received_amount()}</Field.FieldLabel>
				<Input
					id="pr-received"
					type="number"
					min="0"
					step="0.01"
					required={!!form.receivedOn}
					bind:value={form.received}
				/>
			</Field.Field>
		</div>
		{#if type?.public_grant}
			<label class="flex min-h-11 items-center gap-3 text-sm">
				<Checkbox bind:checked={form.published} />
				{m.practice_publish()}
			</label>
		{/if}
		<Field.Field>
			<Field.FieldLabel for="pr-note">{m.practice_note()}</Field.FieldLabel>
			<Textarea id="pr-note" rows={3} bind:value={form.note} />
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>
