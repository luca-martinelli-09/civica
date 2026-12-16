<script lang="ts">
	import PageSection from '#lib/components/app/page-section.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import SwitchField from '#lib/components/app/switch-field.svelte';
	import Choice from '#lib/components/app/choice.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import { slug } from '#lib/slug.js';

	let { types }: { types: Schemas['RelationshipType'][] } = $props();

	let open = $state(false);
	let editing = $state<string | null>(null);
	let codeTouched = $state(false);
	// i campi numerici legati a <input type="number"> diventano numeri, vuoti restano ''
	let form = $state<{
		code: string;
		name: string;
		min_age: number | string;
		guardian_consent_under: number | string;
		guardian_consent_rule: string;
		active: boolean;
	}>({
		code: '',
		name: '',
		min_age: '',
		guardian_consent_under: '',
		guardian_consent_rule: 'one',
		active: true
	});

	function edit(t?: Schemas['RelationshipType']) {
		editing = t?.id ?? null;
		codeTouched = !!t;
		form = t
			? {
					...t,
					min_age: t.min_age ?? '',
					guardian_consent_under: t.guardian_consent_under ?? ''
				}
			: {
					code: '',
					name: '',
					min_age: '',
					guardian_consent_under: '',
					guardian_consent_rule: 'one',
					active: true
				};
		open = true;
	}

	function save() {
		const num = (v: number | string) => (v === '' || v == null ? null : Number(v));
		const body: Schemas['RelationshipTypeInput'] = {
			...form,
			min_age: num(form.min_age),
			guardian_consent_under: num(form.guardian_consent_under)
		};
		return editing
			? api(`/relationship-types/${editing}`, { method: 'PUT', body })
			: api('/relationship-types', { method: 'POST', body });
	}

	type T = Schemas['RelationshipType'];
	const columns: Column<T>[] = [
		{ label: m.org_name(), cell: nameCell, primary: true },
		{ label: m.reltype_min_age(), cell: minAgeCell, has: (t) => t.min_age != null },
		{
			label: m.reltype_col_consent(),
			cell: consentCell,
			has: (t) => t.guardian_consent_under != null
		}
	];
</script>

{#snippet nameCell(t: T)}<span class="font-medium">{t.name}</span>{/snippet}
{#snippet minAgeCell(t: T)}{t.min_age ?? '—'}{/snippet}
{#snippet consentCell(t: T)}{t.guardian_consent_under ?? '—'}{/snippet}
{#snippet menu(t: T)}
	<RowMenu
		name={t.name}
		actions={[{ label: m.edit(), onselect: () => edit(t) }]}
		remove={{ run: () => api(`/relationship-types/${t.id}`, { method: 'DELETE' }) }}
	/>
{/snippet}

<PageSection bare title={m.reltype_title()}>
	{#snippet description()}{m.reltype_description()}{/snippet}
	{#snippet action()}
		<Button size="sm" variant="outline" onclick={() => edit()}>
			<PlusIcon data-icon="inline-start" />
			{m.reltype_new()}
		</Button>
	{/snippet}
	<DataTable
		rows={types}
		key={(t) => t.id}
		name={(t) => t.name}
		label={m.reltype_title()}
		muted={(t) => !t.active}
		{columns}
		{menu}
		empty={{ title: m.reltype_empty() }}
	/>
</PageSection>

<FormDialog bind:open title={editing ? form.name : m.reltype_new()} onsubmit={save}>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="rt-name">{m.org_name()}</Field.FieldLabel>
			<Input
				id="rt-name"
				required
				bind:value={form.name}
				oninput={() => !codeTouched && (form.code = slug(form.name))}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="rt-code">{m.org_code()}</Field.FieldLabel>
			<Input
				id="rt-code"
				class="font-mono"
				required
				bind:value={form.code}
				oninput={() => (codeTouched = true)}
			/>
		</Field.Field>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="rt-min">{m.reltype_min_age()}</Field.FieldLabel>
				<Input id="rt-min" type="number" min="0" max="120" bind:value={form.min_age} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="rt-consent">{m.reltype_consent_under()}</Field.FieldLabel>
				<Input
					id="rt-consent"
					type="number"
					min="0"
					max="18"
					bind:value={form.guardian_consent_under}
				/>
			</Field.Field>
		</div>
		<Field.FieldDescription>{m.reltype_requirements_hint()}</Field.FieldDescription>
		<Field.Field>
			<Field.FieldLabel for="rt-rule">{m.reltype_consent_rule()}</Field.FieldLabel>
			<Choice
				id="rt-rule"
				items={[
					{ value: 'one', label: m.signature_rule_one() },
					{ value: 'one_with_declaration', label: m.signature_rule_one_with_declaration() },
					{ value: 'both', label: m.signature_rule_both() }
				]}
				bind:value={form.guardian_consent_rule}
			/>
		</Field.Field>
		<SwitchField id="rt-active" label={m.org_active()} bind:checked={form.active} />
	</Field.FieldGroup>
</FormDialog>
