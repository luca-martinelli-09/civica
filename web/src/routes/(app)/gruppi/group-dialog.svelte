<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { Switch } from '#lib/components/ui/switch/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { slug } from '#lib/slug.js';

	let {
		open = $bindable(false),
		group = null,
		units,
		lists
	}: {
		open: boolean;
		group?: Schemas['StandingGroup'] | null;
		units: Schemas['Unit'][];
		lists: Schemas['OptionList'][];
	} = $props();

	let codeTouched = $state(false);
	let form = $state({ code: '', name: '', section_id: '', position_list_id: '', active: true });

	$effect(() => {
		if (!open) return;
		codeTouched = !!group;
		form = {
			code: group?.code ?? '',
			name: group?.name ?? '',
			section_id: group?.section_id ?? units[0]?.id ?? '',
			position_list_id: group?.position_list_id ?? '',
			active: group?.active ?? true
		};
	});

	async function save() {
		const body = {
			...form,
			position_list_id: form.position_list_id || null
		} satisfies Schemas['GroupInput'];
		if (group) {
			await api(`/standing-groups/${group.id}`, { method: 'PUT', body });
		} else {
			const { id } = await api<Schemas['Saved']>('/standing-groups', { method: 'POST', body });
			await goto(resolve('/(app)/gruppi/[id]', { id }));
		}
	}
</script>

<FormDialog bind:open title={group ? m.groups_edit() : m.groups_new()} onsubmit={save}>
	<Field.FieldGroup>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="group-name">{m.org_name()}</Field.FieldLabel>
				<Input
					id="group-name"
					required
					bind:value={form.name}
					oninput={() => !codeTouched && (form.code = slug(form.name))}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="group-code">{m.org_code()}</Field.FieldLabel>
				<Input
					id="group-code"
					class="font-mono"
					required
					bind:value={form.code}
					oninput={() => (codeTouched = true)}
				/>
			</Field.Field>
		</div>
		<Field.Field>
			<Field.FieldLabel for="group-unit">{m.offers_unit()}</Field.FieldLabel>
			<Choice
				id="group-unit"
				required
				items={units.map((u) => ({ value: u.id, label: u.name }))}
				bind:value={form.section_id}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="group-list">{m.groups_positions()}</Field.FieldLabel>
			<Choice
				id="group-list"
				items={[
					{ value: '', label: m.groups_no_positions() },
					...lists.map((l) => ({ value: l.id, label: l.name }))
				]}
				bind:value={form.position_list_id}
			/>
		</Field.Field>
		<Field.Field orientation="horizontal">
			<Field.FieldLabel for="group-active">{m.checks_active()}</Field.FieldLabel>
			<Switch id="group-active" bind:checked={form.active} />
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>
