<script lang="ts">
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { resolve } from '$app/paths';
	import PencilIcon from '@lucide/svelte/icons/pencil';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, type Schemas } from '#lib/api.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import SelectionBar from '#lib/components/app/selection-bar.svelte';
	import { batch } from '#lib/batch.js';
	import { reload } from '#lib/reload.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import PersonPicker from '#lib/components/person/person-picker.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import PageSection from '#lib/components/app/page-section.svelte';
	import FileClockIcon from '@lucide/svelte/icons/file-clock';
	import TagIcon from '@lucide/svelte/icons/tag';
	import * as Field from '#lib/components/ui/field/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import FilterBar from '#lib/components/app/filter-bar.svelte';
	import { date, today } from '#lib/format.js';
	import { filtering, passes, type FilterField } from '#lib/filters.js';
	import { m } from '#lib/paraglide/messages.js';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	const positionsOf = (group: Schemas['StandingGroup'] | undefined) =>
		data.lists.find((l) => l.id === group?.position_list_id)?.items.filter((i) => i.active) ?? [];
	const positions = $derived(positionsOf(data.group));

	// aggiunta
	let adding = $state(false);
	let person = $state<Schemas['PersonRow'] | null>(null);
	let join = $state({ position: '', from: today(), to: '' });
	let editing = $state<Schemas['GroupMember'] | null>(null);
	function correct(g: Schemas['GroupMember']) {
		editing = g;
		join = { position: g.position ?? '', from: g.valid_from, to: g.valid_to ?? '' };
		adding = true;
	}
	const add = () =>
		api(`/standing-groups/${data.group.id}/members`, {
			method: 'POST',
			body: {
				person_id: person?.id ?? '',
				position: join.position || null,
				valid_from: join.from || null
			} satisfies Schemas['JoinInput']
		});
	const saveMember = () =>
		editing
			? api(`/standing-group-members/${editing.id}`, {
					method: 'PUT',
					body: {
						position: join.position || null,
						valid_from: join.from,
						valid_to: join.to || null
					} satisfies Schemas['MemberInput']
				})
			: add();

	// passaggio e uscita
	let target = $state<Schemas['GroupMember'] | null>(null);
	let changing = $state(false);
	let leaving = $state(false);
	let move = $state({ group: '', position: '', on: today() });
	let lastDay = $state(today());
	const targetGroup = $derived(data.groups.find((g) => g.id === move.group));
	// senza `target` le finestre valgono per i componenti spuntati
	let selected = $state<string[]>([]);
	const keep = async (ids: string[]) => {
		selected = ids;
		await reload();
	};
	const together = (body: Omit<Schemas['MemberBatch'], 'member_ids'>) =>
		batch('/standing-group-members/batch', { ...body, member_ids: selected }, keep).then(
			() => (selected = [])
		);
	function startBulk(kind: 'change' | 'leave') {
		target = null;
		move = { group: data.group.id, position: '', on: today() };
		lastDay = today();
		if (kind === 'change') changing = true;
		else leaving = true;
	}
	const change = () =>
		target
			? changeOne()
			: together({
					action: 'change',
					standing_group_id: move.group,
					position: move.position || null,
					on: move.on
				});
	const changeOne = () =>
		api(`/standing-group-members/${target!.id}/change`, {
			method: 'POST',
			body: {
				standing_group_id: move.group,
				position: move.position || null,
				on: move.on
			} satisfies Schemas['ChangeInput']
		});
	const leave = () =>
		target
			? api(`/standing-group-members/${target.id}/ending`, {
					method: 'POST',
					body: { valid_to: lastDay } satisfies Schemas['LeaveInput']
				})
			: together({ action: 'leave', on: lastDay });
	const name = (g: Schemas['GroupMember']) => `${g.first_name} ${g.last_name}`;

	const columns: Column<Schemas['GroupMember']>[] = [
		{
			label: m.members_person(),
			cell: personCell,
			primary: true,
			sort: 'persona',
			value: (g) => `${g.last_name} ${g.first_name}`
		},
		{
			label: m.groups_position(),
			cell: positionCell,
			has: (g) => !!(g.position_label ?? g.position),
			sort: 'posizione',
			value: (g) => g.position_label ?? g.position
		},
		{ label: m.groups_from(), cell: fromCell, from: 'lg', sort: 'dal', value: (g) => g.valid_from },
		{
			label: m.groups_col_to(),
			cell: toCell,
			from: 'lg',
			has: (g) => !!g.valid_to,
			sort: 'al',
			value: (g) => g.valid_to
		}
	];
	const startChange = (g: Schemas['GroupMember']) => {
		target = g;
		move = { group: data.group.id, position: g.position ?? '', on: today() };
		changing = true;
	};

	const fields = $derived<FilterField[]>([
		{ key: 'storico', label: m.groups_history(), icon: FileClockIcon, kind: 'bool' },
		...(positions.length
			? [
					{
						key: 'posizione',
						label: m.groups_position(),
						icon: TagIcon,
						kind: 'select' as const,
						nullable: true,
						options: positions.map((p) => ({ value: p.code, label: p.label }))
					}
				]
			: [])
	]);
	const rows = $derived(
		data.members.filter((g) => passes(page.url.searchParams.get('posizione'), g.position))
	);
	function clearHistory() {
		goto(resolve('/(app)/gruppi/[id]', { id: data.group.id }), { reset: false });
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
	<RowMenu
		name={name(g)}
		actions={[
			{ label: m.groups_member_edit(), onselect: () => correct(g) },
			...(g.valid_to
				? []
				: [
						{ label: m.groups_change(), onselect: () => startChange(g) },
						{
							label: m.groups_leave(),
							onselect: () => ((target = g), (lastDay = today()), (leaving = true))
						}
					])
		]}
		remove={{ run: () => api(`/standing-group-members/${g.id}`, { method: 'DELETE' }) }}
	/>
{/snippet}

<svelte:head><title>{data.group.name} · {m.groups_title()} · {data.site.name}</title></svelte:head>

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

<PageSection bare title={m.groups_members()} count={rows.length}>
	{#snippet action()}
		<Button
			size="sm"
			variant="outline"
			onclick={() => (
				(editing = null),
				(person = null),
				(join = { position: '', from: today(), to: '' }),
				(adding = true)
			)}
		>
			<PlusIcon data-icon="inline-start" />
			{m.groups_add()}
		</Button>
	{/snippet}
	<FilterBar {fields} search={false} />
	<DataTable
		{rows}
		key={(g) => g.id}
		{name}
		label={m.groups_members()}
		{columns}
		{menu}
		muted={(g) => !!g.valid_to}
		empty={{ title: m.groups_members_none() }}
		filtered={filtering(page.url.searchParams, fields)}
		onclear={clearHistory}
		defaultSort="persona"
		bind:selected
	/>
	<SelectionBar
		count={selected.length}
		label={m.groups_selected({ count: selected.length })}
		onclear={() => (selected = [])}
	>
		<Button size="sm" onclick={() => startBulk('change')}>{m.groups_change()}</Button>
		<Button size="sm" variant="outline" onclick={() => startBulk('leave')}
			>{m.groups_leave()}</Button
		>
	</SelectionBar>
</PageSection>

<FormDialog
	bind:open={adding}
	title={editing ? name(editing) : m.groups_add()}
	onsubmit={saveMember}
>
	<Field.FieldGroup>
		{#if !editing}
			<PersonPicker id="join-person" label={m.members_person()} bind:person />
		{/if}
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
			<DatePicker id="join-from" required={!!editing} bind:value={join.from} />
		</Field.Field>
		{#if editing}
			<Field.Field>
				<Field.FieldLabel for="join-to">{m.groups_col_to()}</Field.FieldLabel>
				<DatePicker id="join-to" min={join.from} bind:value={join.to} />
			</Field.Field>
		{/if}
	</Field.FieldGroup>
</FormDialog>

<FormDialog
	bind:open={changing}
	title={target ? m.groups_change_title({ name: name(target) }) : m.groups_change()}
	description={target ? undefined : m.groups_selected({ count: selected.length })}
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
	title={target ? m.groups_leave_title({ name: name(target) }) : m.groups_leave()}
	description={target ? undefined : m.groups_selected({ count: selected.length })}
	destructive
	onsubmit={leave}
>
	<Field.Field>
		<Field.FieldLabel for="leave-on">{m.groups_leave_on()}</Field.FieldLabel>
		<DatePicker id="leave-on" required bind:value={lastDay} />
	</Field.Field>
</FormDialog>
