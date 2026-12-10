<script lang="ts">
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import PencilIcon from '@lucide/svelte/icons/pencil';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import Trash2Icon from '@lucide/svelte/icons/trash-2';
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import { slug } from '#lib/slug.js';

	/** Piani rate: righe con quota e regola di scadenza; valgono per gli addebiti futuri. */
	let { plans }: { plans: Schemas['InstallmentPlan'][] } = $props();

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

	function describe(rule: Record<string, unknown>) {
		if (rule.kind === 'fixed') return m.plans_rule_fixed_on({ date: String(rule.date) });
		if (rule.kind === 'after_enrollment') return m.plans_rule_after_on({ days: Number(rule.days) });
		return m.plans_rule_monthly_on({ day: Number(rule.day_of_month), count: Number(rule.count) });
	}

	let open = $state(false);
	let editing = $state<string | null>(null);
	let name = $state('');
	let lines = $state<Line[]>([]);

	function edit(p?: Schemas['InstallmentPlan']) {
		editing = p?.code ?? null;
		name = p?.name ?? '';
		lines = p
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
			: [blank()];
		open = true;
	}

	const rule = (l: Line) =>
		l.kind === 'fixed'
			? { kind: 'fixed', date: l.date }
			: l.kind === 'after_enrollment'
				? { kind: 'after_enrollment', days: l.days }
				: { kind: 'monthly', day_of_month: l.day, count: l.count };

	const save = () =>
		api('/installment-plans', {
			method: 'PUT',
			body: {
				code: editing ?? slug(name),
				name,
				lines: lines.map((l) => ({
					share_bp: Math.round(l.percent * 100),
					// regola libera nello schema: il backend la valida
					due_rule: rule(l) as unknown as Record<string, never>,
					min_amount_cents: l.min == null ? null : Math.round(l.min * 100)
				}))
			} satisfies Schemas['InstallmentPlan']
		});
</script>

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.plans_title()}</h2></Card.Title>
		<Card.Description>{plans.length ? m.plans_description() : m.plans_empty()}</Card.Description>
	</Card.Header>
	{#if plans.length > 0}
		<Card.Content>
			<ul class="flex flex-col divide-y rounded-md border">
				{#each plans as p (p.code)}
					<li class="flex items-center gap-3 px-3 py-2">
						<div class="flex min-w-0 flex-1 flex-col gap-1">
							<span class="font-medium">{p.name}</span>
							<span class="text-xs text-muted-foreground">
								{p.lines
									.map(
										(l) => `${l.share_bp / 100}% ${describe(l.due_rule as Record<string, unknown>)}`
									)
									.join(' · ')}
							</span>
						</div>
						<Button
							variant="ghost"
							size="icon"
							aria-label={m.plans_edit({ name: p.name })}
							onclick={() => edit(p)}
						>
							<PencilIcon />
						</Button>
					</li>
				{/each}
			</ul>
		</Card.Content>
	{/if}
	<Card.Footer>
		<Button variant="outline" onclick={() => edit()}>
			<PlusIcon data-icon="inline-start" />
			{m.plans_new()}
		</Button>
	</Card.Footer>
</Card.Root>

<FormDialog bind:open title={editing ? name : m.plans_new()} onsubmit={save}>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="plan-name">{m.org_name()}</Field.FieldLabel>
			<Input id="plan-name" required bind:value={name} />
		</Field.Field>
		{#each lines as l, i (i)}
			<Field.FieldSet class="rounded-md border p-3">
				<Field.FieldLegend variant="label">{m.plans_line({ n: i + 1 })}</Field.FieldLegend>
				<div class="grid gap-3 sm:grid-cols-2">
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
							<Input id="line-{i}-count" type="number" min="1" max="60" bind:value={l.count} />
						</Field.Field>
					{:else if l.kind === 'after_enrollment'}
						<Field.Field>
							<Field.FieldLabel for="line-{i}-days">{m.plans_days()}</Field.FieldLabel>
							<Input id="line-{i}-days" type="number" min="0" bind:value={l.days} />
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
		<Button
			variant="outline"
			size="sm"
			class="self-start"
			onclick={() => (lines = [...lines, { ...blank(), percent: 0, kind: 'fixed' }])}
		>
			<PlusIcon data-icon="inline-start" />
			{m.plans_add_line()}
		</Button>
	</Field.FieldGroup>
</FormDialog>
