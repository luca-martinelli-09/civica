<script lang="ts">
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import { invalidateAll } from '$app/navigation';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import PencilIcon from '@lucide/svelte/icons/pencil';
	import XIcon from '@lucide/svelte/icons/x';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import CustomFieldInputs from '#lib/components/app/custom-field-inputs.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';

	let {
		person,
		relationships,
		guardians,
		fieldGroups,
		lists
	}: {
		person: Schemas['Person'];
		relationships: Schemas['PersonRelationship'][];
		guardians: Schemas['FamilyLink'][];
		/** Campi personalizzati dei rapporti. */
		fieldGroups: Schemas['FieldGroup'][];
		lists: Schemas['OptionList'][];
	} = $props();

	let open = $state(false);
	let types = $state<Schemas['RelationshipType'][]>([]);
	let error = $state<string | null>(null);
	let form = $state({ type: '', from: '', guardian: '', note: '' });
	let custom = $state<Record<string, unknown>>({});
	let editing = $state<Schemas['PersonRelationship'] | null>(null);
	let editOpen = $state(false);

	const fields = $derived(fieldGroups.flatMap((g) => g.fields).filter((f) => f.active));
	const blank = () =>
		Object.fromEntries(fields.map((f) => [f.key, f.type === 'multi_choice' ? [] : null]));
	const values = (r: Schemas['PersonRelationship']) => r.custom as Record<string, unknown>;
	const itemLabel = (f: Schemas['FieldDef'], code: unknown) =>
		lists.find((l) => l.id === f.option_list_id)?.items.find((i) => i.code === code)?.label ??
		String(code);
	/** I valori da mostrare nella riga: i sì/no veri come etichetta, gli altri «campo: valore». */
	function shown(r: Schemas['PersonRelationship']) {
		return fields.flatMap((f) => {
			const v = values(r)[f.key];
			if (v == null || v === '' || v === false || (Array.isArray(v) && v.length === 0)) return [];
			if (v === true) return [{ key: f.key, flag: true, text: f.label }];
			const text =
				f.type === 'date'
					? date(String(v))
					: f.type === 'choice'
						? itemLabel(f, v)
						: Array.isArray(v)
							? v.map((c) => itemLabel(f, c)).join(', ')
							: String(v);
			return [{ key: f.key, flag: false, text: `${f.label}: ${text}` }];
		});
	}
	/** Solo i valori dati; i testi vuoti non contano. */
	const given = (c: Record<string, unknown>) =>
		Object.fromEntries(
			Object.entries(c).filter(
				([, v]) => v != null && v !== '' && !(Array.isArray(v) && v.length === 0)
			)
		);

	const signers = $derived(guardians.filter((g) => !g.valid_to && g.can_sign));
	const chosen = $derived(types.find((t) => t.id === form.type));
	const date = (iso: string) => new Date(iso).toLocaleDateString(getLocale());

	async function add() {
		error = null;
		try {
			types = (await api<Schemas['RelationshipType'][]>('/relationship-types')).filter(
				(t) => t.active
			);
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
			return;
		}
		custom = blank();
		form = {
			type: types[0]?.id ?? '',
			from: new Date().toISOString().slice(0, 10),
			guardian: signers[0]?.person_id ?? '',
			note: ''
		};
		open = true;
	}

	const save = () =>
		api('/person-relationships', {
			method: 'POST',
			body: {
				relationship_type_id: form.type,
				person_id: person.id,
				valid_from: form.from || null,
				guardian_consent_person_id:
					chosen?.guardian_consent_under != null && form.guardian ? form.guardian : null,
				note: form.note || null,
				custom: given(custom) as Schemas['NewRelationship']['custom']
			} satisfies Schemas['NewRelationship']
		});

	function edit(r: Schemas['PersonRelationship']) {
		editing = r;
		custom = { ...blank(), ...values(r) };
		editOpen = true;
	}

	/** Solo i campi cambiati; i testi vuoti tolgono il valore. */
	function saveCustom() {
		const before = editing ? values(editing) : {};
		const changed = Object.fromEntries(
			Object.entries(custom)
				.map(([k, v]) => [k, v === '' ? null : v])
				.filter(([k, v]) => JSON.stringify(v) !== JSON.stringify(before[k as string] ?? null))
		);
		return api(`/person-relationships/${editing?.id}/custom`, { method: 'PUT', body: changed });
	}

	async function end(id: string) {
		error = null;
		try {
			await api(`/person-relationships/${id}/end`, { method: 'POST' });
			await invalidateAll();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}
</script>

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.rel_title()}</h2></Card.Title>
		{#if relationships.length === 0}<Card.Description>{m.rel_empty()}</Card.Description>{/if}
	</Card.Header>
	{#if relationships.length > 0 || error}
		<Card.Content class="flex flex-col gap-3">
			{#if error}<ErrorAlert message={error} />{/if}
			<ul class="flex flex-col divide-y rounded-md border">
				{#each relationships as r (r.id)}
					<li class="flex items-center gap-3 px-3 py-2" class:opacity-60={!r.active}>
						<div class="flex min-w-0 flex-1 flex-col gap-1">
							<span class="font-medium">{r.type_name}</span>
							<div class="flex flex-wrap items-center gap-1 text-xs text-muted-foreground">
								{#each shown(r) as v (v.key)}
									{#if v.flag}<Badge variant="outline">{v.text}</Badge>{:else}<span>{v.text} ·</span
										>{/if}
								{/each}
								<span>
									{r.valid_to
										? m.access_period({ from: date(r.valid_from), to: date(r.valid_to) })
										: m.access_since({ from: date(r.valid_from) })}
								</span>
								{#if r.guardian_consent_name}
									<span>· {m.rel_authorized_by({ name: r.guardian_consent_name })}</span>
								{/if}
								{#if r.note}<span>· {r.note}</span>{/if}
							</div>
						</div>
						{#if fields.length > 0}
							<Button
								variant="ghost"
								size="icon"
								aria-label={m.rel_edit_fields({ name: r.type_name })}
								onclick={() => edit(r)}
							>
								<PencilIcon />
							</Button>
						{/if}
						{#if r.active}
							<Button
								variant="ghost"
								size="icon"
								aria-label={m.rel_end({ name: r.type_name })}
								onclick={() => end(r.id)}
							>
								<XIcon />
							</Button>
						{/if}
					</li>
				{/each}
			</ul>
		</Card.Content>
	{/if}
	<Card.Footer>
		<Button variant="outline" onclick={add}>
			<PlusIcon data-icon="inline-start" />
			{m.rel_add()}
		</Button>
	</Card.Footer>
</Card.Root>

<FormDialog
	bind:open
	title={m.rel_add()}
	description={`${person.first_name} ${person.last_name}`}
	onsubmit={save}
>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="rel-type">{m.rel_type()}</Field.FieldLabel>
			<Choice
				id="rel-type"
				items={types.map((t) => ({ value: t.id, label: t.name }))}
				bind:value={form.type}
			/>
			{#if types.length === 0}
				<Field.FieldDescription>{m.rel_no_types()}</Field.FieldDescription>
			{/if}
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="rel-from">{m.season_starts()}</Field.FieldLabel>
			<DatePicker id="rel-from" bind:value={form.from} />
		</Field.Field>
		{#if chosen?.guardian_consent_under != null}
			<Field.Field>
				<Field.FieldLabel for="rel-guardian">{m.rel_guardian()}</Field.FieldLabel>
				<Choice
					id="rel-guardian"
					items={[
						{ value: '', label: '—' },
						...signers.map((g) => ({ value: g.person_id, label: `${g.first_name} ${g.last_name}` }))
					]}
					bind:value={form.guardian}
				/>
				<Field.FieldDescription>
					{m.rel_guardian_hint({ age: chosen.guardian_consent_under })}
				</Field.FieldDescription>
			</Field.Field>
		{/if}
		<Field.Field>
			<Field.FieldLabel for="rel-note">{m.access_note()}</Field.FieldLabel>
			<Input id="rel-note" bind:value={form.note} />
		</Field.Field>
	</Field.FieldGroup>
	{#if fields.length > 0}<CustomFieldInputs
			{fields}
			{lists}
			bind:form={custom}
			prefix="rel-cf"
		/>{/if}
</FormDialog>

<FormDialog
	bind:open={editOpen}
	title={editing?.type_name ?? ''}
	description={`${person.first_name} ${person.last_name}`}
	onsubmit={saveCustom}
>
	<CustomFieldInputs {fields} {lists} bind:form={custom} prefix="rel-cf" />
</FormDialog>
