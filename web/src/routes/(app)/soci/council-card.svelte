<script lang="ts">
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import { api, type Schemas } from '#lib/api.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import SelectionBar from '#lib/components/app/selection-bar.svelte';
	import { date as day, today } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { categoryName } from '#lib/membership.js';
	import Choice from '#lib/components/app/choice.svelte';

	/** Strumenti per il consiglio: ratifiche delle ammissioni al pagamento e morosità proposta. */
	let {
		toRatify,
		lapsing,
		ending,
		comingOfAge,
		types,
		onopen
	}: {
		toRatify: Schemas['Member'][];
		lapsing: Schemas['Member'][];
		/** Gli stati manuali che chiudono il rapporto (la decadenza per prima). */
		ending: { value: string; label: string; lapse: boolean }[];
		comingOfAge: Schemas['ComingOfAge'][];
		types: Schemas['MembershipType'][];
		onopen: (id: string) => void;
	} = $props();

	let selected = $state<string[]>([]);
	let ref = $state('');
	let on = $state(today());
	const date = (iso: string | null | undefined) => (iso ? day(iso) : '—');

	let confirmation = $state<Confirmation | null>(null);
	const promote = (c: Schemas['ComingOfAge']) =>
		(confirmation = {
			title: m.coming_change({ category: categoryName(types, c.proposed_category) }),
			detail: `${c.first_name} ${c.last_name}`,
			action: m.confirm_yes(),
			run: () =>
				api(`/memberships/${c.membership_id}/category`, {
					method: 'PUT',
					body: { category: c.proposed_category } satisfies Schemas['CategoryChange']
				})
		});

	// la ratifica dei selezionati: delibera e data nella finestra
	let ratifying = $state(false);
	const ratify = () =>
		api('/memberships/ratification', {
			method: 'POST',
			body: {
				membership_ids: selected,
				ratified_on: on,
				decision_ref: ref
			} satisfies Schemas['Ratification']
		}).then(() => {
			selected = [];
			ref = '';
		});
	// la decadenza dei selezionati fra gli scaduti: stato, delibera, motivo e data nella finestra
	let lapseSelected = $state<string[]>([]);
	let lapsingOpen = $state(false);
	let lapse = $state({ code: '', reason: '', ref: '', on: today() });
	function openLapse() {
		lapse = {
			code: (ending.find((e) => e.lapse) ?? ending[0])?.value ?? '',
			reason: m.lapse_default_reason(),
			ref: '',
			on: today()
		};
		lapsingOpen = true;
	}
	const lapseSubmit = () =>
		api('/memberships/lapse', {
			method: 'POST',
			body: {
				membership_ids: lapseSelected,
				code: lapse.code,
				reason: lapse.reason,
				decision_ref: lapse.ref,
				ended_on: lapse.on
			} satisfies Schemas['Lapse']
		}).then(() => {
			lapseSelected = [];
		});
	const ratifyColumns: Column<Schemas['Member']>[] = [
		{ label: m.council_col_number(), cell: ratifyNumber, from: 'lg' },
		{ label: m.members_person(), cell: ratifyName, primary: true },
		{ label: m.council_col_admitted(), cell: ratifyAdmitted }
	];
	const lapsingColumns: Column<Schemas['Member']>[] = [
		{ label: m.council_col_number(), cell: ratifyNumber, from: 'lg' },
		{ label: m.members_person(), cell: lapsingName, primary: true },
		{ label: m.members_status(), cell: lapsingStatus },
		{ label: m.members_covered(), cell: lapsingCovered }
	];
	const comingColumns: Column<Schemas['ComingOfAge']>[] = [
		{ label: m.members_person(), cell: comingName, primary: true },
		{ label: m.council_col_birth(), cell: comingBirth },
		{ label: m.members_category(), cell: comingCategory, from: 'lg' }
	];
</script>

{#snippet ratifyNumber(s: Schemas['Member'])}{s.member_number}{/snippet}
{#snippet ratifyName(s: Schemas['Member'])}{s.last_name} {s.first_name}{/snippet}
{#snippet ratifyAdmitted(s: Schemas['Member'])}{date(s.admitted_on)}{/snippet}
{#snippet lapsingName(s: Schemas['Member'])}
	<button type="button" class="text-left hover:underline" onclick={() => onopen(s.id)}>
		{s.last_name}
		{s.first_name}
	</button>
{/snippet}
{#snippet lapsingStatus(s: Schemas['Member'])}{s.status_label ?? s.status_code}{/snippet}
{#snippet lapsingCovered(s: Schemas['Member'])}{date(s.covered_until)}{/snippet}
{#snippet comingName(c: Schemas['ComingOfAge'])}
	<button type="button" class="text-left hover:underline" onclick={() => onopen(c.membership_id)}>
		{c.member_number} · {c.last_name}
		{c.first_name}
	</button>
{/snippet}
{#snippet comingBirth(c: Schemas['ComingOfAge'])}{date(c.birth_date)}{/snippet}
{#snippet comingCategory(c: Schemas['ComingOfAge'])}{categoryName(types, c.category)}{/snippet}
{#snippet comingMenu(c: Schemas['ComingOfAge'])}
	<RowMenu
		name={`${c.last_name} ${c.first_name}`}
		actions={[
			{
				label: m.coming_change({ category: categoryName(types, c.proposed_category) }),
				onselect: () => promote(c)
			}
		]}
	/>
{/snippet}

{#if toRatify.length > 0}
	<PageSection bare title={m.ratify_title()}>
		{#snippet description()}{m.ratify_description()}{/snippet}
		<DataTable
			rows={toRatify}
			key={(s) => s.id}
			name={(s) => `${s.last_name} ${s.first_name}`}
			label={m.ratify_title()}
			columns={ratifyColumns}
			bind:selected
		/>
		<SelectionBar
			count={selected.length}
			label={m.bulk_selected({ count: selected.length })}
			onclear={() => (selected = [])}
		>
			<Button size="sm" onclick={() => (ratifying = true)}>{m.ratify_submit()}</Button>
		</SelectionBar>
	</PageSection>

	<FormDialog
		bind:open={ratifying}
		title={m.ratify_submit()}
		description={m.bulk_selected({ count: selected.length })}
		submitLabel={m.ratify_submit()}
		onsubmit={ratify}
	>
		<div class="grid gap-3 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="ratify-ref">{m.apps_ref()}</Field.FieldLabel>
				<Input id="ratify-ref" required bind:value={ref} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="ratify-on">{m.apps_decided_on()}</Field.FieldLabel>
				<DatePicker id="ratify-on" bind:value={on} />
			</Field.Field>
		</div>
	</FormDialog>
{/if}

{#if lapsing.length > 0}
	<PageSection bare title={m.lapsing_title()}>
		{#snippet description()}{m.lapsing_description()}{/snippet}
		<DataTable
			rows={lapsing}
			key={(s) => s.id}
			name={(s) => `${s.last_name} ${s.first_name}`}
			label={m.lapsing_title()}
			columns={lapsingColumns}
			bind:selected={lapseSelected}
		/>
		<SelectionBar
			count={lapseSelected.length}
			label={m.bulk_selected({ count: lapseSelected.length })}
			onclear={() => (lapseSelected = [])}
		>
			<Button size="sm" disabled={ending.length === 0} onclick={openLapse}
				>{m.lapse_submit()}</Button
			>
		</SelectionBar>
	</PageSection>

	<FormDialog
		bind:open={lapsingOpen}
		title={m.lapse_submit()}
		description={m.bulk_selected({ count: lapseSelected.length })}
		submitLabel={m.lapse_submit()}
		onsubmit={lapseSubmit}
	>
		{#if ending.length > 1}
			<Field.Field>
				<Field.FieldLabel for="lapse-status">{m.members_status()}</Field.FieldLabel>
				<Choice id="lapse-status" items={ending} bind:value={lapse.code} />
			</Field.Field>
		{/if}
		<div class="grid gap-3 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="lapse-ref">{m.apps_ref()}</Field.FieldLabel>
				<Input id="lapse-ref" required bind:value={lapse.ref} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="lapse-on">{m.lapse_ended_on()}</Field.FieldLabel>
				<DatePicker id="lapse-on" bind:value={lapse.on} />
			</Field.Field>
		</div>
		<Field.Field>
			<Field.FieldLabel for="lapse-reason">{m.members_reason()}</Field.FieldLabel>
			<Input id="lapse-reason" required bind:value={lapse.reason} />
		</Field.Field>
	</FormDialog>
{/if}

{#if comingOfAge.length > 0}
	<PageSection bare title={m.coming_title()}>
		{#snippet description()}{m.coming_description()}{/snippet}
		<div class="flex flex-col gap-3">
			<DataTable
				rows={comingOfAge}
				key={(c) => c.membership_id}
				name={(c) => `${c.last_name} ${c.first_name}`}
				label={m.coming_title()}
				columns={comingColumns}
				menu={comingMenu}
			/>
		</div>
	</PageSection>
{/if}

<ConfirmDialog bind:confirmation />
