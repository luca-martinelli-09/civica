<script lang="ts">
	import CardList from '#lib/components/app/card-list.svelte';
	import EllipsisIcon from '@lucide/svelte/icons/ellipsis';
	import { invalidateAll } from '$app/navigation';
	import { api, type Schemas } from '#lib/api.js';
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as DropdownMenu from '#lib/components/ui/dropdown-menu/index.js';
	import * as Empty from '#lib/components/ui/empty/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { getLocale } from '#lib/paraglide/runtime.js';

	/** Le tessere di affiliazione della persona, con correzione ed eliminazione. */
	let { cards }: { cards: Schemas['Card'][] } = $props();
	const date = (iso: string) => new Date(`${iso}T12:00:00`).toLocaleDateString(getLocale());
	const today = new Date().toLocaleDateString('sv');

	let editing = $state<Schemas['Card'] | null>(null);
	let form = $state({ number: '', type: '', from: '', to: '', insurance: '' });
	function edit(c: Schemas['Card']) {
		form = {
			number: c.card_number ?? '',
			type: c.card_type ?? '',
			from: c.valid_from,
			to: c.valid_to,
			insurance: c.insurance ?? ''
		};
		editing = c;
	}
	const save = () =>
		api(`/cards/${editing!.id}`, {
			method: 'PUT',
			body: {
				card_number: form.number || null,
				card_type: form.type || null,
				valid_from: form.from,
				valid_to: form.to,
				insurance: form.insurance || null
			} satisfies Schemas['CardChange']
		}).then(() => invalidateAll());

	let confirmation = $state<Confirmation | null>(null);
	const remove = (c: Schemas['Card']) =>
		(confirmation = {
			title: m.ms_card_delete({ name: [c.body_name, c.card_number].filter(Boolean).join(' ') }),
			run: () => api(`/cards/${c.id}`, { method: 'DELETE' }).then(() => invalidateAll())
		});
</script>

<PageSection title={m.person_cards_title()} class="col-span-full border-b-0">
	{#if cards.length === 0}
		<Empty.Root class="rounded-lg border">
			<Empty.Header>
				<Empty.Description>{m.person_cards_empty()}</Empty.Description>
			</Empty.Header>
		</Empty.Root>
	{:else}
		<div class="hidden overflow-x-auto rounded-lg border md:block">
			<Table.Root>
				<Table.Header>
					<Table.Row>
						<Table.Head>{m.cards_body()}</Table.Head>
						<Table.Head>{m.cards_number()}</Table.Head>
						<Table.Head>{m.cards_type()}</Table.Head>
						<Table.Head>{m.cards_validity()}</Table.Head>
						<Table.Head>{m.cards_insurance()}</Table.Head>
						<Table.Head class="w-10"><span class="sr-only">{m.person_more()}</span></Table.Head>
					</Table.Row>
				</Table.Header>
				<Table.Body>
					{#each cards as c (c.id)}
						<Table.Row class={c.valid_to < today ? 'text-muted-foreground' : ''}>
							<Table.Cell class="font-medium">{c.body_name}</Table.Cell>
							<Table.Cell class="font-mono">{c.card_number ?? '—'}</Table.Cell>
							<Table.Cell>{c.card_type ?? '—'}</Table.Cell>
							<Table.Cell class="tabular-nums">
								{date(c.valid_from)} – {date(c.valid_to)}
								{#if c.valid_to < today}<Badge variant="outline" class="ml-1"
										>{m.ms_expired()}</Badge
									>{/if}
							</Table.Cell>
							<Table.Cell>{c.insurance ?? '—'}</Table.Cell>
							<Table.Cell class="py-1">
								{@render actions(c)}
							</Table.Cell>
						</Table.Row>
					{/each}
				</Table.Body>
			</Table.Root>
		</div>
		<CardList items={cards} key={(c) => c.id} label={m.cards_title()}>
			{#snippet item(c)}
				<div
					class={[
						'flex min-w-0 flex-1 flex-col gap-1',
						c.valid_to < today && 'text-muted-foreground'
					]}
				>
					<span class="font-medium">{c.body_name}</span>
					<span class="tabular-nums">
						{date(c.valid_from)} – {date(c.valid_to)}
						{#if c.valid_to < today}<Badge variant="outline" class="ml-1">{m.ms_expired()}</Badge
							>{/if}
					</span>
					<span class="text-muted-foreground">
						{[c.card_number, c.card_type, c.insurance].filter(Boolean).join(' · ')}
					</span>
				</div>
				{@render actions(c)}
			{/snippet}
		</CardList>
	{/if}
</PageSection>

<FormDialog
	bind:open={() => editing !== null, (o) => !o && (editing = null)}
	title={m.ms_card_edit()}
	description={editing?.body_name}
	onsubmit={save}
>
	<div class="grid gap-4 sm:grid-cols-2">
		<Field.Field>
			<Field.FieldLabel for="card-number">{m.cards_number()}</Field.FieldLabel>
			<Input id="card-number" bind:value={form.number} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="card-type">{m.cards_type()}</Field.FieldLabel>
			<Input id="card-type" bind:value={form.type} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="card-from">{m.period_from()}</Field.FieldLabel>
			<DatePicker id="card-from" bind:value={form.from} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="card-to">{m.period_to()}</Field.FieldLabel>
			<DatePicker id="card-to" bind:value={form.to} />
		</Field.Field>
		<Field.Field class="sm:col-span-2">
			<Field.FieldLabel for="card-insurance">{m.cards_insurance()}</Field.FieldLabel>
			<Input id="card-insurance" bind:value={form.insurance} />
		</Field.Field>
	</div>
</FormDialog>

<ConfirmDialog bind:confirmation />

{#snippet actions(c: (typeof cards)[number])}
	<DropdownMenu.Root>
		<DropdownMenu.Trigger>
			{#snippet child({ props })}
				<Button
					{...props}
					variant="ghost"
					size="icon-sm"
					aria-label={`${m.person_more()}: ${c.body_name}`}
				>
					<EllipsisIcon />
				</Button>
			{/snippet}
		</DropdownMenu.Trigger>
		<DropdownMenu.Content align="end">
			<DropdownMenu.Item onSelect={() => edit(c)}>{m.edit()}</DropdownMenu.Item>
			<DropdownMenu.Item variant="destructive" onSelect={() => remove(c)}>
				{m.ms_delete()}
			</DropdownMenu.Item>
		</DropdownMenu.Content>
	</DropdownMenu.Root>
{/snippet}
