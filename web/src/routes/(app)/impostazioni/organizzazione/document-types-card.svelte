<script lang="ts">
	import PageSection from '#lib/components/app/page-section.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import { slug } from '#lib/slug.js';

	let { types }: { types: Schemas['DocumentType'][] } = $props();

	let open = $state(false);
	let editing = $state<string | null>(null);
	let codeTouched = $state(false);
	/** I giorni di avviso si scrivono separati da virgola: "30, 15, 0". */
	let days = $state('30, 15, 0');
	let form = $state<Schemas['DocumentTypeInput']>(blank());

	function blank(): Schemas['DocumentTypeInput'] {
		return {
			code: '',
			name: '',
			has_expiry: true,
			privacy_class: 'common',
			needs_verification: false,
			reminder_days: [30, 15, 0],
			active: true
		};
	}

	function edit(t?: Schemas['DocumentType']) {
		editing = t?.id ?? null;
		codeTouched = !!t;
		form = t ? { ...t } : blank();
		days = form.reminder_days.join(', ');
		open = true;
	}

	function save() {
		const body = {
			...form,
			reminder_days: days
				.split(',')
				.map((d) => d.trim())
				.filter(Boolean)
				.map(Number)
		};
		return editing
			? api(`/document-types/${editing}`, { method: 'PUT', body })
			: api('/document-types', { method: 'POST', body });
	}

	type T = Schemas['DocumentType'];
	const columns: Column<T>[] = [
		{ label: m.org_name(), cell: nameCell, primary: true },
		{ label: m.doctypes_col_reminders(), cell: remindersCell, has: (t) => t.has_expiry },
		{ label: m.field_privacy(), cell: privacyCell, has: (t) => t.privacy_class === 'special' }
	];
</script>

{#snippet nameCell(t: T)}<span class="font-medium">{t.name}</span>{/snippet}
{#snippet remindersCell(t: T)}{t.has_expiry
		? m.doctypes_reminders({ days: t.reminder_days.join(', ') })
		: '—'}{/snippet}
{#snippet privacyCell(t: T)}
	{#if t.privacy_class === 'special'}<Badge variant="outline">{m.privacy_special()}</Badge
		>{:else}{m.privacy_common()}{/if}
{/snippet}
{#snippet menu(t: T)}
	<RowMenu name={t.name} actions={[{ label: m.edit(), onselect: () => edit(t) }]} />
{/snippet}

<PageSection title={m.doctypes_title()}>
	{#snippet description()}{m.doctypes_description()}{/snippet}
	{#snippet action()}
		<Button size="sm" variant="outline" onclick={() => edit()}>
			<PlusIcon data-icon="inline-start" />
			{m.doctypes_new()}
		</Button>
	{/snippet}
	{#if types.length === 0}
		<p class="text-sm text-muted-foreground">{m.doctypes_empty()}</p>
	{:else}
		<DataTable
			rows={types}
			key={(t) => t.id}
			name={(t) => t.name}
			label={m.doctypes_title()}
			muted={(t) => !t.active}
			{columns}
			{menu}
		/>
	{/if}
</PageSection>

<FormDialog bind:open title={editing ? form.name : m.doctypes_new()} onsubmit={save}>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="dt-name">{m.org_name()}</Field.FieldLabel>
			<Input
				id="dt-name"
				required
				bind:value={form.name}
				oninput={() => !codeTouched && (form.code = slug(form.name))}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="dt-code">{m.org_code()}</Field.FieldLabel>
			<Input
				id="dt-code"
				class="font-mono"
				required
				bind:value={form.code}
				oninput={() => (codeTouched = true)}
			/>
		</Field.Field>
		<Field.Field orientation="horizontal">
			<Checkbox id="dt-expiry" bind:checked={form.has_expiry} />
			<Field.FieldLabel for="dt-expiry" class="font-normal"
				>{m.doctypes_has_expiry()}</Field.FieldLabel
			>
		</Field.Field>
		{#if form.has_expiry}
			<Field.Field>
				<Field.FieldLabel for="dt-days">{m.doctypes_days()}</Field.FieldLabel>
				<Input id="dt-days" inputmode="numeric" bind:value={days} />
				<Field.FieldDescription>{m.doctypes_days_hint()}</Field.FieldDescription>
			</Field.Field>
		{/if}
		<Field.Field>
			<Field.FieldLabel for="dt-privacy">{m.field_privacy()}</Field.FieldLabel>
			<Choice
				id="dt-privacy"
				items={[
					{ value: 'common', label: m.privacy_common() },
					{ value: 'special', label: m.privacy_special() }
				]}
				bind:value={form.privacy_class}
			/>
		</Field.Field>
		<Field.Field orientation="horizontal">
			<Checkbox id="dt-verify" bind:checked={form.needs_verification} />
			<Field.FieldLabel for="dt-verify" class="font-normal"
				>{m.doctypes_verification()}</Field.FieldLabel
			>
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>
