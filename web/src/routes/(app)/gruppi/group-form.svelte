<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, type Schemas } from '#lib/api.js';
	import FormPage from '#lib/components/app/form-page.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import FormSection from '#lib/components/app/form-section.svelte';
	import SwitchField from '#lib/components/app/switch-field.svelte';
	import type { Crumb } from '#lib/components/app/crumbs.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import { slug } from '#lib/slug.js';

	/** Nuovo gruppo o modifica di uno, su una pagina sua. */
	let {
		group = null,
		units,
		lists,
		title,
		crumbs,
		current
	}: {
		title: string;
		crumbs: Crumb[];
		current?: string;
		group?: Schemas['StandingGroup'] | null;
		units: Schemas['Unit'][];
		lists: Schemas['OptionList'][];
	} = $props();

	// svelte-ignore state_referenced_locally
	let codeTouched = $state(!!group);
	// svelte-ignore state_referenced_locally
	let form = $state({
		code: group?.code ?? '',
		name: group?.name ?? '',
		section_id: group?.section_id ?? units[0]?.id ?? '',
		position_list_id: group?.position_list_id ?? '',
		active: group?.active ?? true
	});

	async function save() {
		const body = {
			...form,
			position_list_id: form.position_list_id || null
		} satisfies Schemas['GroupInput'];
		if (group) return api(`/standing-groups/${group.id}`, { method: 'PUT', body });
		const { id } = await api<Schemas['Saved']>('/standing-groups', { method: 'POST', body });
		// il gruppo nuovo apre la sua scheda, al posto del modulo vuoto
		await goto(resolve('/(app)/gruppi/[id]', { id }), { replaceState: true, invalidateAll: true });
	}
</script>

<FormPage
	{title}
	{crumbs}
	{current}
	cancelHref={group ? undefined : resolve('/(app)/gruppi')}
	value={form}
	onsubmit={save}
>
	<FormSection title={m.offers_section_general()}>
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
		<SwitchField
			id="group-active"
			label={m.checks_active()}
			bind:checked={form.active}
			class="md:col-span-2"
		/>
	</FormSection>
</FormPage>
