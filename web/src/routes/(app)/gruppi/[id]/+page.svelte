<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import ArrowLeftIcon from '@lucide/svelte/icons/arrow-left';
	import PencilIcon from '@lucide/svelte/icons/pencil';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import PersonPicker from '#lib/components/person/person-picker.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { Switch } from '#lib/components/ui/switch/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import GroupDialog from '../group-dialog.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	const today = () => new Date().toISOString().slice(0, 10);
	const date = (iso: string) => new Date(iso).toLocaleDateString(getLocale());
	const positionsOf = (group: Schemas['StandingGroup'] | undefined) =>
		data.lists.find((l) => l.id === group?.position_list_id)?.items.filter((i) => i.active) ?? [];
	const positions = $derived(positionsOf(data.group));

	let editing = $state(false);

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

	function toggleHistory(on: boolean) {
		const url = resolve('/(app)/gruppi/[id]', { id: data.group.id });
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- url viene da resolve()
		goto(on ? `${url}?storico=1` : url, { reset: false });
	}
</script>

<svelte:head><title>{data.group.name} · {m.groups_title()} · {m.app_name()}</title></svelte:head>

<header class="flex flex-col gap-2">
	<Button variant="ghost" size="sm" class="self-start" href={resolve('/(app)/gruppi')}>
		<ArrowLeftIcon data-icon="inline-start" />
		{m.groups_back()}
	</Button>
	<div class="flex flex-wrap items-end justify-between gap-3">
		<h1 class="text-[28px] leading-tight font-[650] tracking-[-0.02em]">{data.group.name}</h1>
		<Button variant="outline" onclick={() => (editing = true)}>
			<PencilIcon data-icon="inline-start" />
			{m.groups_edit()}
		</Button>
	</div>
</header>

<Card.Root class="max-w-4xl">
	<Card.Header>
		<Card.Title><h2>{m.groups_members()}</h2></Card.Title>
		<Field.Field orientation="horizontal" class="w-fit">
			<Switch id="group-history" checked={data.history} onCheckedChange={toggleHistory} />
			<Field.FieldLabel for="group-history" class="font-normal"
				>{m.groups_history()}</Field.FieldLabel
			>
		</Field.Field>
	</Card.Header>
	{#if data.members.length > 0}
		<Card.Content>
			<ul class="flex flex-col divide-y rounded-md border">
				{#each data.members as g (g.id)}
					<li class="flex flex-wrap items-center gap-3 px-3 py-2" class:opacity-60={g.valid_to}>
						<div class="flex min-w-0 flex-1 flex-col">
							<a
								class="font-medium hover:underline"
								href={resolve('/(app)/persone/[id]', { id: g.person_id })}
							>
								{g.last_name}
								{g.first_name}
							</a>
							<span class="text-xs text-muted-foreground">
								{g.position_label ?? g.position ?? ''}
								{g.valid_to
									? `${m.groups_since({ date: date(g.valid_from) })} ${m.groups_to({ date: date(g.valid_to) })}`
									: m.groups_since({ date: date(g.valid_from) })}
							</span>
						</div>
						{#if !g.valid_to}
							<Button
								size="sm"
								variant="outline"
								onclick={() => {
									target = g;
									move = { group: data.group.id, position: g.position ?? '', on: today() };
									changing = true;
								}}
							>
								{m.groups_change()}
							</Button>
							<Button
								size="sm"
								variant="ghost"
								onclick={() => ((target = g), (lastDay = today()), (leaving = true))}
							>
								{m.groups_leave()}
							</Button>
						{/if}
					</li>
				{/each}
			</ul>
		</Card.Content>
	{/if}
	<Card.Footer>
		<Button
			onclick={() => ((person = null), (join = { position: '', from: today() }), (adding = true))}
		>
			<PlusIcon data-icon="inline-start" />
			{m.groups_add()}
		</Button>
	</Card.Footer>
</Card.Root>

<GroupDialog bind:open={editing} group={data.group} units={data.units} lists={data.lists} />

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
			<Input id="join-from" type="date" bind:value={join.from} />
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
			<Input id="move-on" type="date" required bind:value={move.on} />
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
		<Input id="leave-on" type="date" required bind:value={lastDay} />
	</Field.Field>
</FormDialog>
