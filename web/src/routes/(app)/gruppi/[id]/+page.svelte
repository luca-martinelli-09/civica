<script lang="ts">
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import PencilIcon from '@lucide/svelte/icons/pencil';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, type Schemas } from '#lib/api.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import PersonPicker from '#lib/components/person/person-picker.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { Switch } from '#lib/components/ui/switch/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	const today = () => new Date().toISOString().slice(0, 10);
	const date = (iso: string) => new Date(iso).toLocaleDateString(getLocale());
	const positionsOf = (group: Schemas['StandingGroup'] | undefined) =>
		data.lists.find((l) => l.id === group?.position_list_id)?.items.filter((i) => i.active) ?? [];
	const positions = $derived(positionsOf(data.group));

	// aggiunta
	let adding = $state(false);
	let person = $state<Schemas['PersonRow'] | null>(null);
	let join = $state({ position: '', from: today() });
	const add = () =>
		api(`/standing-groups/${data.group.id}/members`, {
			method: 'POST',
			body: {
				person_id: person?.id ?? '',
				position: join.position || null,
				valid_from: join.from || null
			} satisfies Schemas['JoinInput']
		});

	// passaggio e uscita
	let target = $state<Schemas['GroupMember'] | null>(null);
	let changing = $state(false);
	let leaving = $state(false);
	let move = $state({ group: '', position: '', on: today() });
	let lastDay = $state(today());
	const targetGroup = $derived(data.groups.find((g) => g.id === move.group));
	const change = () =>
		api(`/standing-group-members/${target!.id}/change`, {
			method: 'POST',
			body: {
				standing_group_id: move.group,
				position: move.position || null,
				on: move.on
			} satisfies Schemas['ChangeInput']
		});
	const leave = () =>
		api(`/standing-group-members/${target!.id}/end`, {
			method: 'POST',
			body: { valid_to: lastDay } satisfies Schemas['LeaveInput']
		});
	const name = (g: Schemas['GroupMember']) => `${g.first_name} ${g.last_name}`;

	const columns: Column<Schemas['GroupMember']>[] = [
		{ label: m.members_person(), cell: personCell, primary: true },
		{
			label: m.groups_position(),
			cell: positionCell,
			has: (g) => !!(g.position_label ?? g.position)
		},
		{ label: m.groups_from(), cell: fromCell, from: 'lg' },
		{ label: m.groups_col_to(), cell: toCell, from: 'lg', has: (g) => !!g.valid_to }
	];
	const startChange = (g: Schemas['GroupMember']) => {
		target = g;
		move = { group: data.group.id, position: g.position ?? '', on: today() };
		changing = true;
	};

	function toggleHistory(on: boolean) {
		const url = resolve('/(app)/gruppi/[id]', { id: data.group.id });
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- url viene da resolve()
		goto(on ? `${url}?storico=1` : url, { reset: false });
	}
</script>

{#snippet personCell(g: Schemas['GroupMember'])}
	<!-- eslint-disable svelte/no-navigation-without-resolve -- la scheda viene da resolve(), più la sezione -->
	<a
		class="font-medium hover:underline"
		href={`${resolve('/(app)/persone/[id]', { id: g.person_id })}?sezione=attivita`}
	>
		{g.last_name}
		{g.first_name}
	</a>
	<!-- eslint-enable svelte/no-navigation-without-resolve -->
{/snippet}
{#snippet positionCell(g: Schemas['GroupMember'])}{g.position_label ?? g.position ?? ''}{/snippet}
{#snippet fromCell(g: Schemas['GroupMember'])}{date(g.valid_from)}{/snippet}
{#snippet toCell(g: Schemas['GroupMember'])}{g.valid_to ? date(g.valid_to) : ''}{/snippet}
{#snippet menu(g: Schemas['GroupMember'])}
	{#if !g.valid_to}
		<RowMenu
			name={name(g)}
			actions={[
				{ label: m.groups_change(), onselect: () => startChange(g) },
				{
					label: m.groups_leave(),
					onselect: () => ((target = g), (lastDay = today()), (leaving = true))
				}
			]}
		/>
	{/if}
{/snippet}

<svelte:head><title>{data.group.name} · {m.groups_title()} · {m.app_name()}</title></svelte:head>

<PageHeader
	crumbs={[{ label: m.groups_title(), href: resolve('/(app)/gruppi') }]}
	title={data.group.name}
	count={data.members.length}
>
	<Button variant="outline" href={resolve('/(app)/gruppi/[id]/modifica', { id: data.group.id })}>
		<PencilIcon data-icon="inline-start" />
		{m.groups_edit()}
	</Button>
</PageHeader>

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.groups_members()}</h2></Card.Title>
		<Field.Field orientation="horizontal" class="w-fit">
			<Switch id="group-history" checked={data.history} onCheckedChange={toggleHistory} />
			<Field.FieldLabel for="group-history" class="font-normal"
				>{m.groups_history()}</Field.FieldLabel
			>
		</Field.Field>
		<Card.Action>
			<Button
				size="sm"
				variant="outline"
				onclick={() => ((person = null), (join = { position: '', from: today() }), (adding = true))}
			>
				<PlusIcon data-icon="inline-start" />
				{m.groups_add()}
			</Button>
		</Card.Action>
	</Card.Header>
	{#if data.members.length > 0}
		<Card.Content>
			<DataTable
				rows={data.members}
				key={(g) => g.id}
				{name}
				label={m.groups_members()}
				{columns}
				{menu}
				muted={(g) => !!g.valid_to}
			/>
		</Card.Content>
	{/if}
</Card.Root>

<FormDialog bind:open={adding} title={m.groups_add()} onsubmit={add}>
	<Field.FieldGroup>
		<PersonPicker id="join-person" label={m.members_person()} bind:person />
		{#if positions.length}
			<Field.Field>
				<Field.FieldLabel for="join-position">{m.groups_position()}</Field.FieldLabel>
				<Choice
					id="join-position"
					items={[
						{ value: '', label: '—' },
						...positions.map((p) => ({ value: p.code, label: p.label }))
					]}
					bind:value={join.position}
				/>
			</Field.Field>
		{/if}
		<Field.Field>
			<Field.FieldLabel for="join-from">{m.groups_from()}</Field.FieldLabel>
			<DatePicker id="join-from" bind:value={join.from} />
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>

<FormDialog
	bind:open={changing}
	title={target ? m.groups_change_title({ name: name(target) }) : ''}
	onsubmit={change}
>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="move-group">{m.groups_change_to()}</Field.FieldLabel>
			<Choice
				id="move-group"
				items={data.groups.filter((g) => g.active).map((g) => ({ value: g.id, label: g.name }))}
				bind:value={move.group}
			/>
		</Field.Field>
		{#if positionsOf(targetGroup).length}
			<Field.Field>
				<Field.FieldLabel for="move-position">{m.groups_position()}</Field.FieldLabel>
				<Choice
					id="move-position"
					items={[
						{ value: '', label: '—' },
						...positionsOf(targetGroup).map((p) => ({ value: p.code, label: p.label }))
					]}
					bind:value={move.position}
				/>
			</Field.Field>
		{/if}
		<Field.Field>
			<Field.FieldLabel for="move-on">{m.groups_change_on()}</Field.FieldLabel>
			<DatePicker id="move-on" required bind:value={move.on} />
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>

<FormDialog
	bind:open={leaving}
	title={target ? m.groups_leave_title({ name: name(target) }) : ''}
	destructive
	onsubmit={leave}
>
	<Field.Field>
		<Field.FieldLabel for="leave-on">{m.groups_leave_on()}</Field.FieldLabel>
		<DatePicker id="leave-on" required bind:value={lastDay} />
	</Field.Field>
</FormDialog>
