<script lang="ts">
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import { invalidateAll } from '$app/navigation';
	import PencilIcon from '@lucide/svelte/icons/pencil';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import Trash2Icon from '@lucide/svelte/icons/trash-2';
	import { api, ApiError, UserError, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { Switch } from '#lib/components/ui/switch/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import { slug } from '#lib/slug.js';

	/** Regole di prezzo: sconti e maggiorazioni sulle voci scontabili, con condizione ed effetto. */
	let { rules, catalog }: { rules: Schemas['PriceRule'][]; catalog: Schemas['CatalogField'][] } =
		$props();

	const numeric = $derived(catalog.filter((f) => f.kind === 'number').map((f) => f.field));
	const fixedLabels: Record<string, () => string> = {
		'person.age': m.prule_field_person_age,
		'person.birth_year': m.prule_field_person_birth_year,
		'enrollment.siblings': m.prule_field_siblings,
		'enrollment.person_enrollments': m.prule_field_person_enrollments
	};
	function fieldLabel(field: string) {
		const f = catalog.find((c) => c.field === field);
		if (field.startsWith('enrollment.choices.') && f?.label)
			return m.prule_field_choices({ name: f.label });
		return fixedLabels[field]?.() ?? f?.label ?? field;
	}
	type Effect = {
		percent?: number;
		amount?: number;
		max?: number;
		formula?: string;
		tiers?: { by: string; steps: { from: number; percent?: number; amount?: number }[] };
	};
	function describe(e: Effect) {
		const one = (x: { percent?: number; amount?: number }) =>
			x.percent != null ? `${x.percent}%` : money(x.amount ?? 0);
		const base = e.formula
			? `ƒ ${e.formula}`
			: e.tiers
				? `${fieldLabel(e.tiers.by)}: ${e.tiers.steps.map((s) => `${s.from} → ${one(s)}`).join(', ')}`
				: one(e);
		return e.max ? `${base} (max ${money(e.max)})` : base;
	}

	let open = $state(false);
	let editing = $state<string | null>(null);
	let error = $state<string | null>(null);
	let form = $state(blank());

	function blank() {
		return {
			name: '',
			kind: 'percent',
			value: -10,
			by: 'enrollment.siblings',
			steps: '1: -10, 2: -20',
			formula: '-(enrollment.siblings * 500)',
			max: null as number | null,
			combinable: true,
			condition: '{"all": []}',
			from: '',
			to: '',
			active: true
		};
	}

	function edit(r?: Schemas['PriceRule']) {
		editing = r?.code ?? null;
		form = blank();
		preview = null;
		previewError = null;
		if (r) {
			const e = r.effect as Effect;
			form = {
				...form,
				name: r.name,
				kind: e.formula ? 'formula' : e.tiers ? 'tiers' : e.percent != null ? 'percent' : 'amount',
				formula: e.formula ?? form.formula,
				value: e.percent ?? (e.amount ?? 0) / 100,
				by: e.tiers?.by ?? form.by,
				steps: e.tiers
					? e.tiers.steps.map((s) => `${s.from}: ${s.percent ?? (s.amount ?? 0) / 100}`).join(', ')
					: form.steps,
				max: e.max ? e.max / 100 : null,
				combinable: r.combinable ?? true,
				condition: JSON.stringify(r.condition, null, 2),
				from: r.valid_from ?? '',
				to: r.valid_to ?? '',
				active: r.active ?? true
			};
		}
		open = true;
	}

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
			code: editing ?? (slug(form.name) || 'anteprima'),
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
	function save() {
		if (form.kind === 'formula' && previewed !== form.formula) {
			throw new UserError(m.prule_formula_preview_first());
		}
		return api('/price-rules', { method: 'PUT', body: rule() });
	}

	// anteprima: la regola com'è nel dialogo, sulle ultime iscrizioni, senza salvarla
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

	async function remove(code: string) {
		error = null;
		try {
			await api(`/price-rules/${code}`, { method: 'DELETE' });
			await invalidateAll();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}
	let ask = $state<Confirmation | null>(null);
</script>

<Card.Root class="lg:col-span-2">
	<Card.Header>
		<Card.Title><h2>{m.prule_title()}</h2></Card.Title>
		<Card.Description>{rules.length ? m.prule_description() : m.prule_empty()}</Card.Description>
	</Card.Header>
	{#if rules.length > 0 || error}
		<Card.Content class="flex flex-col gap-3">
			{#if error}<ErrorAlert message={error} />{/if}
			<ul class="flex flex-col divide-y rounded-md border">
				{#each rules as r (r.code)}
					<li class={['flex items-center gap-3 px-3 py-2', !r.active && 'opacity-60']}>
						<div class="flex min-w-0 flex-1 flex-col gap-1">
							<span class="font-medium">{r.name}</span>
							<div class="flex flex-wrap items-center gap-1 text-xs text-muted-foreground">
								<span>{describe(r.effect as Effect)}</span>
								{#if !r.combinable}<Badge variant="outline">{m.prule_not_combinable()}</Badge>{/if}
							</div>
						</div>
						<Button
							variant="ghost"
							size="icon"
							aria-label={m.prule_edit({ name: r.name })}
							onclick={() => edit(r)}
						>
							<PencilIcon />
						</Button>
						<Button
							variant="ghost"
							size="icon"
							aria-label={m.prule_delete({ name: r.name })}
							onclick={() =>
								(ask = { title: m.prule_delete({ name: r.name }), run: () => remove(r.code) })}
						>
							<Trash2Icon />
						</Button>
					</li>
				{/each}
			</ul>
		</Card.Content>
	{/if}
	<Card.Footer>
		<Button variant="outline" onclick={() => edit()}>
			<PlusIcon data-icon="inline-start" />
			{m.prule_new()}
		</Button>
	</Card.Footer>
</Card.Root>

<FormDialog bind:open title={editing ? form.name : m.prule_new()} onsubmit={save}>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="rule-name">{m.org_name()}</Field.FieldLabel>
			<Input id="rule-name" required bind:value={form.name} />
		</Field.Field>
		<div class="grid gap-4 sm:grid-cols-2">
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
						items={numeric.map((f) => ({ value: f, label: fieldLabel(f) }))}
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
		<Field.Field>
			<Field.FieldLabel for="rule-condition">{m.checks_condition()}</Field.FieldLabel>
			<Textarea
				id="rule-condition"
				rows={4}
				class="font-mono text-xs"
				bind:value={form.condition}
			/>
			<Field.FieldDescription>{m.prule_condition_hint()}</Field.FieldDescription>
		</Field.Field>
		<div class="grid gap-4 sm:grid-cols-3">
			<Field.Field>
				<Field.FieldLabel for="rule-max">{m.prule_max()}</Field.FieldLabel>
				<Input id="rule-max" type="number" min="0" step="0.01" bind:value={form.max} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="rule-from">{m.groups_from()}</Field.FieldLabel>
				<DatePicker id="rule-from" bind:value={form.from} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="rule-to">{m.ms_rule_to()}</Field.FieldLabel>
				<DatePicker id="rule-to" bind:value={form.to} />
			</Field.Field>
		</div>
		<Field.Field orientation="horizontal">
			<Field.FieldLabel for="rule-combinable">{m.prule_combinable()}</Field.FieldLabel>
			<Switch id="rule-combinable" bind:checked={form.combinable} />
		</Field.Field>
		<Field.Field orientation="horizontal">
			<Field.FieldLabel for="rule-active">{m.checks_active()}</Field.FieldLabel>
			<Switch id="rule-active" bind:checked={form.active} />
		</Field.Field>
		<div class="flex flex-col gap-2">
			<Button type="button" variant="outline" class="self-start" onclick={tryRule}>
				{m.prule_preview()}
			</Button>
			{#if previewError}<ErrorAlert message={previewError} />{/if}
			{#if preview}
				<p class="text-sm text-muted-foreground">
					{m.prule_preview_summary({ hits: hits.length, total: preview.length })}
				</p>
				<ul class="flex max-h-48 flex-col gap-1 overflow-y-auto text-sm">
					{#each hits as p (p.enrollment_id)}
						<li class="flex justify-between gap-2">
							<span class="truncate">{p.person_name} · {p.offer_name}</span>
							<span class="tabular-nums">
								{money(p.base_cents)} → {money(p.base_cents + p.delta_cents)}
							</span>
						</li>
					{/each}
				</ul>
			{/if}
		</div>
	</Field.FieldGroup>
</FormDialog>

<ConfirmDialog bind:confirmation={ask} />
