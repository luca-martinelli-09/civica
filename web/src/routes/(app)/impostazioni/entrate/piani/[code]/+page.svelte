<script lang="ts">
	import { toCents } from '#lib/revenue.js';
	import { untrack } from 'svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import Trash2Icon from '@lucide/svelte/icons/trash-2';
	import { api, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import FormPage from '#lib/components/app/form-page.svelte';
	import FormSection from '#lib/components/app/form-section.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { NumberField } from '#lib/components/ui/number-field/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { slug } from '#lib/slug.js';
	import type { PageProps } from './$types';

	/** Un piano rate: righe con quota e regola di scadenza; vale per gli addebiti futuri. */
	let { data }: PageProps = $props();

	type Line = {
		percent: number;
		kind: string;
		date: string;
		days: number;
		day: number;
		count: number;
		min: number | null;
	};
	const blank = (): Line => ({
		percent: 100,
		kind: 'monthly',
		date: '',
		days: 0,
		day: 5,
		count: 9,
		min: null
	});

	// lo stato del modulo nasce dal piano caricato e poi vive per conto suo
	const p = untrack(() => data.plan);
	let name = $state(p?.name ?? '');
	let lines = $state<Line[]>(
		p
			? p.lines.map((l) => {
					const r = l.due_rule as Record<string, unknown>;
					return {
						...blank(),
						percent: l.share_bp / 100,
						kind: String(r.kind),
						date: String(r.date ?? ''),
						days: Number(r.days ?? 0),
						day: Number(r.day_of_month ?? 5),
						count: Number(r.count ?? 1),
						min: l.min_amount_cents == null ? null : l.min_amount_cents / 100
					};
				})
			: [blank()]
	);

	const rule = (l: Line) =>
		l.kind === 'fixed'
			? { kind: 'fixed', date: l.date }
			: l.kind === 'after_enrollment'
				? { kind: 'after_enrollment', days: l.days }
				: { kind: 'monthly', day_of_month: l.day, count: l.count };

	const title = $derived(data.plan?.name ?? m.plans_new());
	const back = resolve('/(app)/impostazioni/entrate');
	const crumbs = [
		{ label: m.nav_settings(), href: resolve('/(app)/impostazioni/organizzazione') },
		{ label: m.revenue_title(), href: back }
	];
	async function save() {
		const code = data.plan?.code ?? slug(name);
		await api('/installment-plans', {
			method: 'PUT',
			body: {
				code,
				name,
				lines: lines.map((l) => ({
					share_bp: Math.round(l.percent * 100),
					// regola libera nello schema: il backend la valida
					due_rule: rule(l) as unknown as Record<string, never>,
					min_amount_cents: l.min == null ? null : toCents(l.min)
				}))
			} satisfies Schemas['InstallmentPlan']
		});
		// il piano nuovo apre la sua pagina, al posto del modulo vuoto
		if (!data.plan)
			await goto(resolve('/(app)/impostazioni/entrate/piani/[code]', { code }), {
				replaceState: true,
				invalidateAll: true
			});
	}
</script>

<svelte:head><title>{title} · {data.site.name}</title></svelte:head>

<FormPage {title} {crumbs} cancelHref={p ? undefined : back} value={[name, lines]} onsubmit={save}>
	<FormSection title={m.booking_section_general()}>
		<Field.Field class="md:col-span-2">
			<Field.FieldLabel for="plan-name">{m.org_name()}</Field.FieldLabel>
			<Input id="plan-name" required bind:value={name} />
		</Field.Field>
	</FormSection>

	<FormSection title={m.plans_lines()} description={m.plans_description()} columns={1}>
		{#snippet action()}
			<Button
				variant="outline"
				size="sm"
				onclick={() => (lines = [...lines, { ...blank(), percent: 0, kind: 'fixed' }])}
			>
				<PlusIcon data-icon="inline-start" />
				{m.plans_add_line()}
			</Button>
		{/snippet}
		{#each lines as l, i (i)}
			<Field.FieldSet class="rounded-md border p-3">
				<Field.FieldLegend variant="label">{m.plans_line({ n: i + 1 })}</Field.FieldLegend>
				<div class="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
					<Field.Field>
						<Field.FieldLabel for="line-{i}-percent">{m.plans_share()}</Field.FieldLabel>
						<Input
							id="line-{i}-percent"
							type="number"
							min="0.01"
							max="100"
							step="0.01"
							required
							bind:value={l.percent}
						/>
					</Field.Field>
					<Field.Field>
						<Field.FieldLabel for="line-{i}-kind">{m.plans_rule()}</Field.FieldLabel>
						<Choice
							id="line-{i}-kind"
							items={[
								{ value: 'monthly', label: m.plans_rule_monthly() },
								{ value: 'after_enrollment', label: m.plans_rule_after() },
								{ value: 'fixed', label: m.plans_rule_fixed() }
							]}
							bind:value={l.kind}
						/>
					</Field.Field>
					{#if l.kind === 'monthly'}
						<Field.Field>
							<Field.FieldLabel for="line-{i}-day">{m.plans_day()}</Field.FieldLabel>
							<Input id="line-{i}-day" type="number" min="1" max="28" bind:value={l.day} />
						</Field.Field>
						<Field.Field>
							<Field.FieldLabel for="line-{i}-count">{m.plans_count()}</Field.FieldLabel>
							<NumberField id="line-{i}-count" min={1} max={60} bind:value={l.count} />
						</Field.Field>
					{:else if l.kind === 'after_enrollment'}
						<Field.Field>
							<Field.FieldLabel for="line-{i}-days">{m.plans_days()}</Field.FieldLabel>
							<NumberField id="line-{i}-days" min={0} bind:value={l.days} />
						</Field.Field>
					{:else}
						<Field.Field>
							<Field.FieldLabel for="line-{i}-date">{m.plans_date()}</Field.FieldLabel>
							<DatePicker id="line-{i}-date" required bind:value={l.date} />
						</Field.Field>
					{/if}
					<Field.Field>
						<Field.FieldLabel for="line-{i}-min">{m.plans_min()}</Field.FieldLabel>
						<Input id="line-{i}-min" type="number" min="0" step="0.01" bind:value={l.min} />
					</Field.Field>
				</div>
				{#if lines.length > 1}
					<Button
						variant="ghost"
						size="sm"
						class="self-start"
						onclick={() => (lines = lines.filter((_, j) => j !== i))}
					>
						<Trash2Icon data-icon="inline-start" />
						{m.plans_remove_line()}
					</Button>
				{/if}
			</Field.FieldSet>
		{/each}
	</FormSection>
</FormPage>
