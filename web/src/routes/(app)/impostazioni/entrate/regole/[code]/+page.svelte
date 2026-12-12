<script lang="ts">
	import { untrack } from 'svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, ApiError, UserError, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import FormPage from '#lib/components/app/form-page.svelte';
	import FormSection from '#lib/components/app/form-section.svelte';
	import SwitchField from '#lib/components/app/switch-field.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import { slug } from '#lib/slug.js';
	import { fieldLabel, type Effect } from '../../price-rules.js';
	import type { PageProps } from './$types';

	/** Una regola di prezzo: effetto, quando vale e la prova sulle ultime iscrizioni. */
	let { data }: PageProps = $props();

	const numeric = $derived(data.catalog.filter((f) => f.kind === 'number').map((f) => f.field));

	// lo stato del modulo nasce dalla regola caricata e poi vive per conto suo
	const r = untrack(() => data.rule);
	const eff = (r?.effect ?? {}) as Effect;
	let form = $state({
		name: r?.name ?? '',
		kind: !r
			? 'percent'
			: eff.formula
				? 'formula'
				: eff.tiers
					? 'tiers'
					: eff.percent != null
						? 'percent'
						: 'amount',
		value: r ? (eff.percent ?? (eff.amount ?? 0) / 100) : -10,
		by: eff.tiers?.by ?? 'enrollment.siblings',
		steps: eff.tiers
			? eff.tiers.steps.map((s) => `${s.from}: ${s.percent ?? (s.amount ?? 0) / 100}`).join(', ')
			: '1: -10, 2: -20',
		formula: eff.formula ?? '-(enrollment.siblings * 500)',
		max: (eff.max ? eff.max / 100 : null) as number | null,
		combinable: r?.combinable ?? true,
		condition: r ? JSON.stringify(r.condition, null, 2) : '{"all": []}',
		from: r?.valid_from ?? '',
		to: r?.valid_to ?? '',
		active: r?.active ?? true
	});

	function effect(): Effect {
		const max = form.max ? { max: Math.round(form.max * 100) } : {};
		if (form.kind === 'formula') return { formula: form.formula, ...max };
		if (form.kind === 'tiers') {
			const steps = form.steps
				.split(',')
				.map((s) => s.split(':').map((x) => Number(x.trim())))
				.filter(([f, p]) => Number.isFinite(f) && Number.isFinite(p))
				.map(([from, percent]) => ({ from, percent }));
			return { tiers: { by: form.by, steps }, ...max };
		}
		return form.kind === 'percent'
			? { percent: Number(form.value), ...max }
			: { amount: Math.round(Number(form.value) * 100), ...max };
	}

	function rule(): Schemas['PriceRule'] {
		let condition: unknown;
		try {
			condition = JSON.parse(form.condition);
		} catch {
			throw new UserError(m.prule_condition_invalid());
		}
		return {
			code: data.rule?.code ?? (slug(form.name) || 'anteprima'),
			name: form.name || m.prule_preview(),
			condition: condition as Record<string, never>,
			effect: effect() as Record<string, never>,
			combinable: form.combinable,
			valid_from: form.from || null,
			valid_to: form.to || null,
			active: form.active
		};
	}

	// una formula si salva solo dopo averla provata così com'è
	let previewed = $state<string | null>(null);
	const back = resolve('/(app)/impostazioni/entrate');
	const crumbs = [
		{ label: m.nav_settings(), href: resolve('/(app)/impostazioni/organizzazione') },
		{ label: m.revenue_title(), href: back }
	];
	async function save() {
		if (form.kind === 'formula' && previewed !== form.formula) {
			throw new UserError(m.prule_formula_preview_first());
		}
		const body = rule();
		await api('/price-rules', { method: 'PUT', body });
		// la regola nuova apre la sua pagina, al posto del modulo vuoto
		if (!data.rule)
			await goto(resolve('/(app)/impostazioni/entrate/regole/[code]', { code: body.code }), {
				replaceState: true,
				invalidateAll: true
			});
	}

	// anteprima: la regola com'è nel modulo, sulle ultime iscrizioni, senza salvarla
	let preview = $state<Schemas['RulePreview'][] | null>(null);
	let previewError = $state<string | null>(null);
	async function tryRule() {
		previewError = null;
		try {
			preview = await api<Schemas['RulePreview'][]>('/price-rules/preview', {
				method: 'POST',
				body: rule()
			});
			previewed = form.kind === 'formula' ? form.formula : null;
		} catch (e) {
			preview = null;
			// il dettaglio dice cosa non va nella condizione o nella formula
			previewError =
				e instanceof ApiError
					? [e.message, e.detail].filter(Boolean).join(' · ')
					: e instanceof UserError
						? e.message
						: m.error_internal();
		}
	}
	const hits = $derived(preview?.filter((p) => p.matches && p.delta_cents !== 0) ?? []);
	const title = $derived(data.rule?.name ?? m.prule_new());
</script>

<svelte:head><title>{title} · {m.app_name()}</title></svelte:head>

<FormPage {title} {crumbs} cancelHref={r ? undefined : back} value={form} onsubmit={save}>
	<FormSection title={m.booking_section_general()}>
		<Field.Field class="md:col-span-2">
			<Field.FieldLabel for="rule-name">{m.org_name()}</Field.FieldLabel>
			<Input id="rule-name" required bind:value={form.name} />
		</Field.Field>
		<SwitchField id="rule-combinable" label={m.prule_combinable()} bind:checked={form.combinable} />
		<SwitchField id="rule-active" label={m.checks_active()} bind:checked={form.active} />
	</FormSection>

	<FormSection title={m.prule_effect()} columns={1}>
		<div class="grid gap-4 sm:grid-cols-3">
			<Field.Field>
				<Field.FieldLabel for="rule-kind">{m.prule_effect()}</Field.FieldLabel>
				<Choice
					id="rule-kind"
					items={[
						{ value: 'percent', label: m.prule_kind_percent() },
						{ value: 'amount', label: m.prule_kind_amount() },
						{ value: 'tiers', label: m.prule_kind_tiers() },
						{ value: 'formula', label: m.prule_kind_formula() }
					]}
					bind:value={form.kind}
				/>
			</Field.Field>
			{#if form.kind === 'tiers'}
				<Field.Field>
					<Field.FieldLabel for="rule-by">{m.prule_by()}</Field.FieldLabel>
					<Choice
						id="rule-by"
						items={numeric.map((f) => ({ value: f, label: fieldLabel(data.catalog, f) }))}
						bind:value={form.by}
					/>
				</Field.Field>
			{:else if form.kind !== 'formula'}
				<Field.Field>
					<Field.FieldLabel for="rule-value">
						{form.kind === 'percent' ? m.prule_percent() : m.prices_amount()}
					</Field.FieldLabel>
					<Input id="rule-value" type="number" step="0.01" required bind:value={form.value} />
					<Field.FieldDescription>{m.prule_value_hint()}</Field.FieldDescription>
				</Field.Field>
			{/if}
			<Field.Field>
				<Field.FieldLabel for="rule-max">{m.prule_max()}</Field.FieldLabel>
				<Input id="rule-max" type="number" min="0" step="0.01" bind:value={form.max} />
			</Field.Field>
		</div>
		{#if form.kind === 'formula'}
			<Field.Field>
				<Field.FieldLabel for="rule-formula">{m.prule_formula()}</Field.FieldLabel>
				<Textarea
					id="rule-formula"
					rows={2}
					class="font-mono text-xs"
					required
					bind:value={form.formula}
				/>
				<Field.FieldDescription>
					{m.prule_formula_hint({ fields: ['base', ...numeric].join(', ') })}
				</Field.FieldDescription>
			</Field.Field>
		{/if}
		{#if form.kind === 'tiers'}
			<Field.Field>
				<Field.FieldLabel for="rule-steps">{m.prule_steps()}</Field.FieldLabel>
				<Input id="rule-steps" required bind:value={form.steps} />
				<Field.FieldDescription>{m.prule_steps_hint()}</Field.FieldDescription>
			</Field.Field>
		{/if}
	</FormSection>

	<FormSection title={m.cards_validity()}>
		<Field.Field class="md:col-span-2">
			<Field.FieldLabel for="rule-condition">{m.checks_condition()}</Field.FieldLabel>
			<Textarea
				id="rule-condition"
				rows={4}
				class="font-mono text-xs"
				bind:value={form.condition}
			/>
			<Field.FieldDescription>{m.prule_condition_hint()}</Field.FieldDescription>
		</Field.Field>
		<div class="grid gap-4 sm:grid-cols-2 md:col-span-2">
			<Field.Field>
				<Field.FieldLabel for="rule-from">{m.groups_from()}</Field.FieldLabel>
				<DatePicker id="rule-from" bind:value={form.from} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="rule-to">{m.ms_rule_to()}</Field.FieldLabel>
				<DatePicker id="rule-to" bind:value={form.to} />
			</Field.Field>
		</div>
	</FormSection>

	<FormSection title={m.prule_preview()} columns={1}>
		{#snippet action()}
			<Button type="button" variant="outline" size="sm" onclick={tryRule}>
				{m.prule_preview()}
			</Button>
		{/snippet}
		{#if previewError}<ErrorAlert message={previewError} />{/if}
		{#if preview}
			<div class="flex flex-col gap-2">
				<p class="text-sm text-muted-foreground">
					{m.prule_preview_summary({ hits: hits.length, total: preview.length })}
				</p>
				<ul class="flex flex-col gap-1 text-sm">
					{#each hits as p (p.enrollment_id)}
						<li class="flex justify-between gap-2">
							<span class="truncate">{p.person_name} · {p.offer_name}</span>
							<span class="tabular-nums">
								{money(p.base_cents)} → {money(p.base_cents + p.delta_cents)}
							</span>
						</li>
					{/each}
				</ul>
			</div>
		{/if}
	</FormSection>
</FormPage>
