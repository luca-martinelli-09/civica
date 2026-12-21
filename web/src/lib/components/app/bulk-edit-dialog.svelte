<script lang="ts" module>
	import type { CustomField } from '#lib/custom-fields.js';

	type Choices = { value: string; label: string }[];

	/**
	 * Una cosa da cambiare in massa: la categoria o lo stato manuale dei soci (con le loro scelte),
	 * un campo aggiuntivo, l'archivio o un tag delle persone (con i tag già in uso), la richiesta
	 * alle persone di rivedere i dati nel portale.
	 */
	export type BulkTarget =
		| { kind: 'category'; label: string; choices: Choices }
		| { kind: 'status'; label: string; choices: Choices }
		| { kind: 'custom'; label: string; field: CustomField }
		| { kind: 'archive'; label: string }
		| { kind: 'tag'; label: string; known: string[] }
		| { kind: 'review'; label: string };
</script>

<script lang="ts">
	import { untrack } from 'svelte';
	import { resolve } from '$app/paths';
	import { api, UserError, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import CustomFieldInputs from '#lib/components/app/custom-field-inputs.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { customValue, type CustomList } from '#lib/custom-fields.js';
	import { m } from '#lib/paraglide/messages.js';

	/**
	 * Modifica in massa in tre passi, sul servizio di `/bulk-changes`: cosa cambiare, il riepilogo
	 * (prima e dopo, saltati e perché) e l'esito, da cui si annulla o si riselezionano i saltati.
	 */
	let {
		open = $bindable(false),
		entity,
		ids,
		targets,
		lists,
		onreselect
	}: {
		open: boolean;
		entity: 'memberships' | 'persons' | 'organizations';
		ids: string[];
		targets: BulkTarget[];
		lists: CustomList[];
		/** Seleziona di nuovo i record saltati, per riprovare. */
		onreselect: (ids: string[]) => void;
	} = $props();

	type Change = Schemas['BulkChange'];
	let pick = $state('0');
	let form = $state<Record<string, unknown>>({});
	let clear = $state(false);
	let category = $state('');
	// lo stato manuale: codice, motivo e delibera
	let statusReason = $state('');
	let ref = $state('');
	// archivio: `archive` o `restore`; tag: `add` o `remove`
	let mode = $state('');
	let tag = $state('');
	// la richiesta di revisione: avvisare chi la vede nel portale, all'esecuzione
	let notify = $state(false);
	let change = $state<Change | null>(null);
	let reviewOpen = $state(false);
	let doneOpen = $state(false);
	const target = $derived(targets[Number(pick)]);

	// solo all'apertura: `reset` legge la scelta, che non deve riaprire il dialogo da capo
	$effect(() => {
		if (!open) return;
		untrack(() => {
			pick = '0';
			reset();
		});
	});

	function reset() {
		form = {};
		clear = false;
		category = '';
		statusReason = '';
		ref = '';
		mode = target?.kind === 'archive' ? 'archive' : 'add';
		tag = '';
		notify = false;
	}

	function values(): Record<string, unknown> {
		if (target.kind === 'category') return { category };
		if (target.kind === 'status') return { code: category, reason: statusReason, ref: ref || null };
		if (target.kind === 'archive') return { archived: mode === 'archive' };
		if (target.kind === 'tag') return { tag };
		if (target.kind === 'review') return { reason: statusReason, notify };
		const key = target.field.key;
		const value = form[key];
		// un valore vuoto non cancella: per togliere il valore serve «Svuota il campo»
		if (!clear && (value == null || value === '' || (Array.isArray(value) && !value.length)))
			throw new UserError(m.bulk_edit_value_required());
		return { [key]: clear ? null : value };
	}

	async function preview() {
		change = await api<Change>('/bulk-changes', {
			method: 'POST',
			body: {
				entity,
				action: {
					category: 'set_category',
					status: 'set_status',
					custom: 'set_custom',
					archive: 'set_archived',
					tag: mode === 'remove' ? 'remove_tag' : 'add_tag',
					review: 'request_review'
				}[target.kind],
				ids,
				values: values() as Schemas['BulkChangeInput']['values']
			} satisfies Schemas['BulkChangeInput']
		});
		reviewOpen = true;
	}
	async function run() {
		change = await api<Change>(`/bulk-changes/${change!.id}/run`, { method: 'POST' });
		doneOpen = true;
	}
	async function undo() {
		change = await api<Change>(`/bulk-changes/${change!.id}/reversal`, { method: 'POST' });
	}

	/** Il valore di un record, prima o dopo, come si legge. */
	function shown(v: unknown): string {
		if (target.kind === 'category')
			return target.choices.find((c) => c.value === v)?.label ?? String(v ?? '—');
		if (target.kind === 'status') {
			const code = (v as { code?: string | null } | null)?.code;
			return target.choices.find((c) => c.value === code)?.label ?? code ?? '—';
		}
		if (target.kind === 'archive') return v ? m.bulk_archived() : m.bulk_in_registry();
		if (target.kind === 'tag') return (v as string[] | null)?.join(', ') || '—';
		if (target.kind === 'review') return (v as string | null) ?? m.bulk_review_none();
		const value = (v as Record<string, unknown> | null)?.[target.field.key];
		return customValue(target.field, value, lists);
	}
	const reasons: Record<string, () => string> = {
		'bulk.unchanged': m.bulk_reason_unchanged,
		'bulk.changed': m.bulk_reason_changed,
		'membership.ended': m.bulk_reason_ended,
		'bulk.status_unavailable': m.bulk_reason_status_unavailable,
		'data_review.unreachable': m.bulk_reason_review_unreachable,
		'data_review.not_notified': m.bulk_reason_review_not_notified,
		not_found: m.bulk_reason_not_found
	};
	const reason = (code: string | null | undefined) => (code && reasons[code]?.()) ?? code ?? '';
	const items = (outcome: string) => change?.items.filter((i) => i.outcome === outcome) ?? [];
	const missed = $derived(
		change?.items.filter((i) => i.reason === 'data_review.not_notified').length ?? 0
	);
	const LIMIT = 50;
</script>

<FormDialog
	bind:open
	title={entity === 'memberships'
		? m.bulk_edit_title_members({ count: ids.length })
		: entity === 'organizations'
			? m.bulk_edit_title_orgs({ count: ids.length })
			: m.bulk_edit_title_people({ count: ids.length })}
	submitLabel={m.bulk_edit_preview()}
	doneMessage={m.bulk_edit_preview_ready()}
	onsubmit={preview}
>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="bulk-what">{m.bulk_edit_what()}</Field.FieldLabel>
			<Choice
				id="bulk-what"
				items={targets.map((t, i) => ({ value: String(i), label: t.label }))}
				bind:value={pick}
				onchange={reset}
			/>
		</Field.Field>
		{#if target?.kind === 'category'}
			<Field.Field>
				<Field.FieldLabel for="bulk-category">{m.bulk_edit_new_value()}</Field.FieldLabel>
				<Choice id="bulk-category" required items={target.choices} bind:value={category} />
			</Field.Field>
		{:else if target?.kind === 'status'}
			<Field.Field>
				<Field.FieldLabel for="bulk-status">{m.bulk_edit_new_value()}</Field.FieldLabel>
				<Choice id="bulk-status" required items={target.choices} bind:value={category} />
				<Field.FieldDescription>{m.bulk_status_hint()}</Field.FieldDescription>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="bulk-reason">{m.bulk_status_reason()}</Field.FieldLabel>
				<Input id="bulk-reason" required bind:value={statusReason} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="bulk-ref">{m.bulk_status_ref()}</Field.FieldLabel>
				<Input id="bulk-ref" bind:value={ref} />
			</Field.Field>
		{:else if target?.kind === 'archive'}
			<Field.Field>
				<Field.FieldLabel for="bulk-archive">{m.bulk_edit_new_value()}</Field.FieldLabel>
				<Choice
					id="bulk-archive"
					items={[
						{ value: 'archive', label: m.bulk_archive_do() },
						{ value: 'restore', label: m.bulk_archive_undo() }
					]}
					bind:value={mode}
				/>
				<Field.FieldDescription>{m.bulk_archive_hint()}</Field.FieldDescription>
			</Field.Field>
		{:else if target?.kind === 'tag'}
			<Field.Field>
				<Field.FieldLabel for="bulk-tag-mode">{m.bulk_tag_mode()}</Field.FieldLabel>
				<Choice
					id="bulk-tag-mode"
					items={[
						{ value: 'add', label: m.bulk_tag_add() },
						{ value: 'remove', label: m.bulk_tag_remove() }
					]}
					bind:value={mode}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="bulk-tag">{m.bulk_tag()}</Field.FieldLabel>
				<Input id="bulk-tag" required maxlength={40} list="bulk-tags" bind:value={tag} />
				<datalist id="bulk-tags">
					{#each target.known as t (t)}<option value={t}></option>{/each}
				</datalist>
			</Field.Field>
		{:else if target?.kind === 'review'}
			<Field.Field>
				<Field.FieldLabel for="bulk-review-reason">{m.data_review_reason()}</Field.FieldLabel>
				<Textarea
					id="bulk-review-reason"
					name="reason"
					required
					maxlength={1000}
					rows={4}
					bind:value={statusReason}
				/>
				<Field.FieldDescription>{m.bulk_review_hint()}</Field.FieldDescription>
			</Field.Field>
			<Field.Field orientation="horizontal">
				<Checkbox id="bulk-review-notify" bind:checked={notify} />
				<Field.FieldContent>
					<Field.FieldLabel for="bulk-review-notify" class="font-normal"
						>{m.data_review_notify()}</Field.FieldLabel
					>
					<Field.FieldDescription>{m.bulk_review_notify_hint()}</Field.FieldDescription>
				</Field.FieldContent>
			</Field.Field>
		{:else if target?.kind === 'custom'}
			{#if !clear}
				<CustomFieldInputs fields={[target.field]} {lists} bind:form prefix="bulk" />
			{/if}
			<Field.Field orientation="horizontal">
				<Checkbox id="bulk-clear" bind:checked={clear} />
				<Field.FieldLabel for="bulk-clear" class="font-normal"
					>{m.bulk_edit_clear()}</Field.FieldLabel
				>
			</Field.Field>
			<Field.FieldDescription>{m.bulk_edit_clear_hint()}</Field.FieldDescription>
		{/if}
	</Field.FieldGroup>
</FormDialog>

{#if change}
	<FormDialog
		bind:open={reviewOpen}
		wide
		title={m.bulk_edit_review({ changed: change.changed, skipped: change.skipped })}
		submitLabel={m.bulk_edit_apply({ count: change.changed })}
		doneMessage={m.bulk_edit_applied()}
		disabled={change.changed === 0}
		onsubmit={run}
	>
		{@render outcome('pending', true)}
		{@render outcome('skipped', false)}
	</FormDialog>

	<FormDialog
		bind:open={doneOpen}
		title={change.status === 'undone'
			? m.bulk_edit_undone_title()
			: m.bulk_edit_done({ changed: change.changed, skipped: change.skipped })}
		submitLabel={m.bulk_edit_undo()}
		cancelLabel={m.close()}
		doneMessage={m.bulk_edit_undone()}
		destructive
		disabled={change.status !== 'applied'}
		onsubmit={undo}
	>
		{@render outcome('applied', true)}
		{#if missed > 0}
			<p class="text-sm text-muted-foreground">{m.bulk_review_not_notified({ count: missed })}</p>
		{/if}
		{@render outcome('skipped', false)}
		{#if items('skipped').length > 0}
			<button
				type="button"
				class="self-start text-sm font-medium underline underline-offset-4"
				onclick={() => (onreselect(items('skipped').map((i) => i.id)), (doneOpen = false))}
			>
				{m.bulk_edit_reselect({ count: items('skipped').length })}
			</button>
		{/if}
		<a
			class="self-start text-sm text-muted-foreground underline underline-offset-4"
			href={resolve('/(app)/persone/modifiche')}>{m.bulk_history_title()}</a
		>
	</FormDialog>
{/if}

{#snippet outcome(kind: string, values: boolean)}
	{@const list = items(kind)}
	{#if list.length > 0}
		<section class="flex flex-col gap-2">
			<h3 class="text-sm font-medium">
				{values ? m.bulk_edit_changes() : m.bulk_edit_skipped()}
			</h3>
			<ul class="flex flex-col gap-1 text-sm">
				{#each list.slice(0, LIMIT) as i (i.id)}
					<li class="flex flex-wrap gap-x-2">
						<span class="font-medium">{i.label || '—'}</span>
						{#if values}
							<span class="text-muted-foreground">{shown(i.before)} → {shown(i.after)}</span>
							{#if i.reason}<span class="text-muted-foreground">· {reason(i.reason)}</span>{/if}
						{:else}
							<span class="text-muted-foreground">{reason(i.reason)}</span>
						{/if}
					</li>
				{/each}
			</ul>
			{#if list.length > LIMIT}
				<p class="text-xs text-muted-foreground">
					{m.bulk_edit_more({ count: list.length - LIMIT })}
				</p>
			{/if}
		</section>
	{/if}
{/snippet}
