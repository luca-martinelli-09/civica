<script lang="ts">
	import { toCents } from '#lib/revenue.js';
	import { untrack } from 'svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import FormPage from '#lib/components/app/form-page.svelte';
	import FormSection from '#lib/components/app/form-section.svelte';
	import SwitchField from '#lib/components/app/switch-field.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { NumberField } from '#lib/components/ui/number-field/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { slug } from '#lib/slug.js';
	import StatesEditor from '../../states-editor.svelte';
	import type { PageProps } from './$types';

	/** Un tipo di offerta, nuovo o da modificare: regole, recuperi e stati propri. */
	let { data }: PageProps = $props();

	const deliveries: Record<string, () => string> = {
		group: m.delivery_group,
		individual: m.delivery_individual,
		shifts: m.delivery_shifts,
		membership: m.delivery_membership
	};
	const attendanceFlags = [
		{ key: 'counts_as_present', label: m.flag_counts_as_present },
		{ key: 'counts_as_absence', label: m.flag_counts_as_absence }
	];
	const occurrenceFlags = [
		{ key: 'counts_as_held', label: m.flag_counts_as_held },
		{ key: 'generates_recovery', label: m.flag_generates_recovery },
		{ key: 'counts_as_absence', label: m.flag_counts_as_absence }
	];

	type Row = { code: string; label: string } & Record<string, string | boolean>;
	type Refund = {
		mode: string;
		unit?: string;
		retention?: { amount_cents?: number; percent?: number };
	};
	function refundForm(p: Refund | null | undefined) {
		const r = p?.retention;
		return {
			refund_mode: !p ? '' : p.mode === 'none' ? 'none' : (p.unit ?? 'day'),
			retention:
				r?.percent != null
					? String(r.percent)
					: r?.amount_cents != null
						? String(r.amount_cents / 100)
						: '',
			retention_unit: r?.percent != null ? 'pct' : 'eur'
		};
	}
	// stati propri del tipo, o null se li eredita
	const own = (s: Schemas['AttendanceSetting'] | Schemas['OccurrenceSetting']) =>
		s.origin.level === 'offer_type' ? (s.states.map((x) => ({ ...x })) as Row[]) : null;

	// lo stato del modulo nasce dal tipo caricato e poi vive per conto suo
	const t = untrack(() => data.type);
	let codeTouched = $state(!!t);
	let form = $state({
		code: t?.code ?? '',
		name: t?.name ?? '',
		delivery: t?.delivery ?? 'group',
		active: t?.active ?? true,
		guardian_signature_rule: t?.guardian_signature_rule ?? '',
		deduction_rule_code: t?.deduction_rule_code ?? '',
		suspension_effect: t?.suspension_effect ?? '',
		...refundForm(t?.refund_policy as Refund | null | undefined)
	});
	// recupero per assenza (regola del registro)
	let policy = $state<Schemas['OccurrencePolicy']>({
		absence_recovery: false,
		notice_hours: 24,
		max_per_period: 2,
		period_months: 4,
		expires_at_period_end: true,
		...t?.occurrence_policy
	});
	let attendance = $state<Row[] | null>(t ? own(t.attendance) : null);
	let occurrence = $state<Row[] | null>(t ? own(t.occurrence) : null);

	function refundPolicy(): Refund | null {
		if (!form.refund_mode) return null;
		if (form.refund_mode === 'none') return { mode: 'none' };
		const value = Number(form.retention);
		const retention = !form.retention
			? undefined
			: form.retention_unit === 'pct'
				? { percent: value }
				: { amount_cents: toCents(value) };
		return { mode: 'pro_rata_time', unit: form.refund_mode, ...(retention ? { retention } : {}) };
	}

	const back = `${resolve('/(app)/impostazioni/organizzazione')}?sezione=attivita`;
	const crumbs = [
		{ label: m.nav_settings(), href: resolve('/(app)/impostazioni/organizzazione') },
		{ label: m.nav_organization(), href: back }
	];
	const title = $derived(data.type ? data.type.name : m.offer_types_new());
	async function save() {
		const saved = await api<Schemas['OfferTypeSaved'] | undefined>(
			`/offer-types${t ? `/${t.id}` : ''}`,
			{
				method: t ? 'PUT' : 'POST',
				body: {
					...form,
					guardian_signature_rule: form.guardian_signature_rule || null,
					deduction_rule_code: form.deduction_rule_code || null,
					suspension_effect: form.suspension_effect || null,
					refund_policy: refundPolicy() as Record<string, never> | null,
					occurrence_policy: policy.absence_recovery
						? { ...policy, max_per_period: policy.max_per_period || null }
						: null,
					attendance_states: attendance as Schemas['AttendanceState'][] | null,
					occurrence_states: occurrence as Schemas['OccurrenceState'][] | null
				} satisfies Schemas['OfferTypeInput']
			}
		);
		// il tipo nuovo apre la sua pagina, al posto del modulo vuoto
		if (!t && saved)
			await goto(
				resolve('/(app)/impostazioni/organizzazione/tipi-offerta/[id]', { id: saved.id }),
				{
					replaceState: true,
					invalidateAll: true
				}
			);
	}
</script>

<svelte:head>
	<title>{title} · {data.site.name}</title>
</svelte:head>

<FormPage
	{title}
	{crumbs}
	cancelHref={t ? undefined : back}
	value={[form, policy, attendance, occurrence]}
	onsubmit={save}
>
	<FormSection title={m.booking_section_general()}>
		<Field.Field>
			<Field.FieldLabel for="ot-name">{m.org_name()}</Field.FieldLabel>
			<Input
				id="ot-name"
				required
				bind:value={form.name}
				oninput={() => !codeTouched && (form.code = slug(form.name))}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="ot-code">{m.org_code()}</Field.FieldLabel>
			<Input
				id="ot-code"
				class="font-mono"
				required
				bind:value={form.code}
				oninput={() => (codeTouched = true)}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="ot-delivery">{m.offer_types_delivery()}</Field.FieldLabel>
			<Choice
				id="ot-delivery"
				items={Object.entries(deliveries).map(([code, label]) => ({
					value: code,
					label: label()
				}))}
				bind:value={form.delivery}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="ot-signatures">{m.signature_rule()}</Field.FieldLabel>
			<Choice
				id="ot-signatures"
				items={[
					{ value: '', label: m.signature_rule_none() },
					{ value: 'one', label: m.signature_rule_one() },
					{ value: 'one_with_declaration', label: m.signature_rule_one_with_declaration() },
					{ value: 'both', label: m.signature_rule_both() }
				]}
				bind:value={form.guardian_signature_rule}
			/>
		</Field.Field>
		<SwitchField
			id="ot-active"
			class="md:col-span-2"
			label={m.checks_active()}
			bind:checked={form.active}
		/>
	</FormSection>

	<FormSection title={m.offer_type_section_money()}>
		<Field.Field>
			<Field.FieldLabel for="ot-deduction">{m.deduction_rule()}</Field.FieldLabel>
			<Choice
				id="ot-deduction"
				items={[
					{ value: '', label: m.deduction_none() },
					...data.taxRules.map((r) => ({ value: r.code, label: `${r.name} · ${r.legal_ref}` }))
				]}
				bind:value={form.deduction_rule_code}
			/>
			<Field.FieldDescription>{m.deduction_hint()}</Field.FieldDescription>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="ot-suspension">{m.offer_type_suspension()}</Field.FieldLabel>
			<Choice
				id="ot-suspension"
				items={[
					{ value: '', label: m.offer_type_suspension_default() },
					{ value: 'shift', label: m.suspension_effect_shift() },
					{ value: 'reduce', label: m.suspension_effect_reduce() },
					{ value: 'due', label: m.suspension_effect_due() }
				]}
				bind:value={form.suspension_effect}
			/>
			<Field.FieldDescription>{m.offer_type_suspension_hint()}</Field.FieldDescription>
		</Field.Field>
		<div class="grid gap-4 sm:grid-cols-3 md:col-span-2">
			<Field.Field>
				<Field.FieldLabel for="ot-refund">{m.offer_type_refund()}</Field.FieldLabel>
				<Choice
					id="ot-refund"
					items={[
						{ value: '', label: m.offer_type_refund_default() },
						{ value: 'none', label: m.offer_type_refund_none() },
						{ value: 'day', label: m.offer_type_refund_day() },
						{ value: 'month', label: m.offer_type_refund_month() }
					]}
					bind:value={form.refund_mode}
				/>
			</Field.Field>
			{#if form.refund_mode === 'day' || form.refund_mode === 'month'}
				<Field.Field>
					<Field.FieldLabel for="ot-retention">{m.offer_type_retention()}</Field.FieldLabel>
					<Input id="ot-retention" type="number" min="0" step="0.01" bind:value={form.retention} />
				</Field.Field>
				<Field.Field>
					<Field.FieldLabel for="ot-retention-unit">{m.due_late_fee_unit()}</Field.FieldLabel>
					<Choice
						id="ot-retention-unit"
						items={[
							{ value: 'eur', label: '€' },
							{ value: 'pct', label: '%' }
						]}
						bind:value={form.retention_unit}
					/>
				</Field.Field>
			{/if}
		</div>
	</FormSection>

	<FormSection title={m.offer_type_section_recovery()} columns={1}>
		<SwitchField
			id="ot-absence"
			label={m.offer_type_absence_recovery()}
			bind:checked={policy.absence_recovery}
		/>
		{#if policy.absence_recovery}
			<div class="grid gap-4 sm:grid-cols-3">
				<Field.Field>
					<Field.FieldLabel for="ot-notice">{m.offer_type_notice_hours()}</Field.FieldLabel>
					<Input id="ot-notice" type="number" min="0" bind:value={policy.notice_hours} />
				</Field.Field>
				<Field.Field>
					<Field.FieldLabel for="ot-max">{m.offer_type_max_recoveries()}</Field.FieldLabel>
					<NumberField id="ot-max" min={1} bind:value={policy.max_per_period} />
				</Field.Field>
				<Field.Field>
					<Field.FieldLabel for="ot-period">{m.offer_type_period_months()}</Field.FieldLabel>
					<Input id="ot-period" type="number" min="1" max="12" bind:value={policy.period_months} />
				</Field.Field>
			</div>
			<SwitchField
				id="ot-expires"
				label={m.offer_type_recovery_expires()}
				bind:checked={policy.expires_at_period_end}
			/>
		{/if}
	</FormSection>

	<FormSection title={m.offer_type_section_states()} columns={1}>
		<div class="flex flex-col gap-6">
			<StatesEditor
				id="ot-occ"
				legend={m.states_occurrence()}
				flags={occurrenceFlags}
				inherited={data.inherited.occurrence.states as Row[]}
				inheritedFrom={data.inherited.occurrence.origin.name}
				bind:states={occurrence}
			/>
			<StatesEditor
				id="ot-att"
				legend={m.states_attendance()}
				flags={attendanceFlags}
				inherited={data.inherited.attendance.states as Row[]}
				inheritedFrom={data.inherited.attendance.origin.name}
				bind:states={attendance}
			/>
		</div>
	</FormSection>
</FormPage>
