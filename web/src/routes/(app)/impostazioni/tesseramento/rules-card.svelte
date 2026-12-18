<script lang="ts">
	import { reload } from '#lib/reload.js';
	import CircleCheckIcon from '@lucide/svelte/icons/circle-check';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import XIcon from '@lucide/svelte/icons/x';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import PageSection from '#lib/components/app/page-section.svelte';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { m } from '#lib/paraglide/messages.js';

	let {
		entity,
		types,
		rules
	}: { entity: string; types: Schemas['MembershipType'][]; rules: Schemas['StatusRule'][] } =
		$props();

	type Offset = { months: number; days: number };
	type Rule = Schemas['StatusRule'] & { start_offset: Offset; end_offset: Offset };
	type Anchor = Schemas['Anchor'];
	const anchors: Record<string, () => string> = {
		application: m.anchor_application,
		admission: m.anchor_admission,
		period_start: m.anchor_period_start,
		period_end: m.anchor_period_end
	};
	const effects = [
		{ key: 'counts_as_member', label: m.effect_counts_as_member },
		{ key: 'can_vote', label: m.effect_can_vote },
		{ key: 'portal_access', label: m.effect_portal_access },
		{ key: 'card_valid', label: m.effect_card_valid },
		{ key: 'renewal_reminders', label: m.effect_renewal_reminders }
	] as const;

	// bozza modificabile in profondità (serve uno stato, non un derivato): riparte dalle regole
	// salvate a ogni caricamento
	// eslint-disable-next-line svelte/prefer-writable-derived -- i campi delle regole si modificano uno per uno
	let draft = $state<Rule[]>([]);
	$effect.pre(() => {
		draft = rules.map((r) => ({
			...r,
			start_offset: { months: 0, days: 0, ...r.start_offset },
			end_offset: { months: 0, days: 0, ...r.end_offset }
		}));
	});
	let preview = $state<{ json: string; changes: Schemas['ChangedMember'][] } | null>(null);
	let saved = $state(false);
	let error = $state<string | null>(null);
	let pending = $state<'preview' | 'save' | null>(null);
	const current = $derived(JSON.stringify(draft));
	const previewed = $derived(preview?.json === current);

	const blank = (): Rule => ({
		code: '',
		label: '',
		start_anchor: 'period_start',
		start_offset: { months: 0, days: 0 },
		end_anchor: 'period_end',
		end_offset: { months: 0, days: 0 },
		is_manual: false,
		ends_membership: false,
		counts_as_member: false,
		can_vote: false,
		portal_access: false,
		card_valid: false,
		renewal_reminders: true,
		sort: draft.length + 1
	});

	const zero = { months: 0, days: 0 };
	// regole di partenza: socio nuovo per un mese, in regola nel periodo pagato, tre mesi di
	// tolleranza, poi scaduto; onorario e decaduto si danno a mano
	const starter = (): Rule[] =>
		(
			[
				{
					code: 'new',
					label: m.ms_starter_new(),
					start_anchor: 'admission',
					end_anchor: 'admission',
					end_offset: { months: 1, days: -1 },
					counts_as_member: true,
					portal_access: true
				},
				{
					code: 'current',
					label: m.ms_starter_current(),
					start_anchor: 'period_start',
					end_anchor: 'period_end',
					counts_as_member: true,
					can_vote: true,
					portal_access: true,
					card_valid: true
				},
				{
					code: 'grace',
					label: m.ms_starter_grace(),
					start_anchor: 'period_end',
					end_anchor: 'period_end',
					end_offset: { months: 3, days: 0 },
					counts_as_member: true,
					portal_access: true
				},
				{
					code: 'expired',
					label: m.ms_starter_expired(),
					start_anchor: 'period_end',
					start_offset: { months: 3, days: 1 }
				},
				{
					code: 'honorary',
					label: m.ms_starter_honorary(),
					is_manual: true,
					counts_as_member: true,
					can_vote: true,
					renewal_reminders: false
				},
				{
					code: 'lapsed',
					label: m.ms_starter_lapsed(),
					is_manual: true,
					ends_membership: true,
					end_reason_code: 'lapse'
				}
			] satisfies Partial<Rule>[]
		).map((r, i) => ({
			...blank(),
			start_anchor: null,
			end_anchor: null,
			start_offset: zero,
			end_offset: zero,
			...r,
			sort: i + 1
		}));

	function setManual(r: Rule, manual: boolean) {
		r.is_manual = manual;
		r.start_anchor = manual ? null : 'period_start';
		r.end_anchor = manual ? null : 'period_end';
		if (!manual) r.ends_membership = false;
	}

	async function send(previewOnly: boolean) {
		error = null;
		saved = false;
		pending = previewOnly ? 'preview' : 'save';
		try {
			const changes = await api<Schemas['ChangedMember'][]>(
				`/legal-entities/${entity}/membership-status-rules`,
				{
					method: 'PUT',
					body: {
						rules: draft.map((r, i) => ({ ...r, sort: i + 1 })),
						preview: previewOnly
					} satisfies Schemas['RulesInput']
				}
			);
			if (previewOnly) preview = { json: current, changes };
			else {
				saved = true;
				preview = null;
				await reload();
			}
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		} finally {
			pending = null;
		}
	}

	const label = (code: string | null | undefined) =>
		draft.find((r) => r.code === code)?.label ?? code ?? '—';
</script>

<PageSection title={m.ms_rules()}>
	{#snippet description()}{m.ms_rules_description()}{/snippet}
	{#snippet action()}
		<Button size="sm" variant="outline" onclick={() => (draft = [...draft, blank()])}>
			<PlusIcon data-icon="inline-start" />
			{m.ms_rule_add()}
		</Button>
	{/snippet}
	{#if draft.length === 0}
		<Alert.Root>
			<Alert.Title>{m.ms_starter_title()}</Alert.Title>
			<Alert.Description class="flex flex-col items-start gap-2">
				{m.ms_starter_description()}
				<Button size="sm" variant="outline" onclick={() => (draft = starter())}>
					{m.ms_starter_use()}
				</Button>
			</Alert.Description>
		</Alert.Root>
	{/if}
	<ol class="flex flex-col gap-3">
		{#each draft as r, i (i)}
			<li class="flex flex-col gap-3 rounded-md border p-3">
				<div class="flex flex-wrap items-center gap-2">
					<Input
						class="w-32 font-mono"
						aria-label={m.states_code()}
						placeholder={m.states_code()}
						bind:value={r.code}
					/>
					<Input
						class="min-w-40 flex-1"
						aria-label={m.states_label()}
						placeholder={m.states_label()}
						bind:value={r.label}
					/>
					<Field.Field orientation="horizontal" class="w-auto">
						<Checkbox
							id="rule-{i}-manual"
							checked={r.is_manual}
							onCheckedChange={(on) => setManual(r, on)}
						/>
						<Field.FieldLabel for="rule-{i}-manual" class="font-normal">
							{m.ms_rule_manual()}
						</Field.FieldLabel>
					</Field.Field>
					<Button
						variant="ghost"
						size="icon"
						aria-label={m.ms_rule_remove({ label: r.label || r.code })}
						onclick={() => (draft = draft.filter((_, j) => j !== i))}
					>
						<XIcon />
					</Button>
				</div>
				{#if types.length > 1}
					<Choice
						class="w-full sm:w-64"
						aria-label={m.ms_rule_type()}
						items={[
							{ value: '', label: m.ms_rule_all_types() },
							...types.map((t) => ({ value: t.id, label: t.name }))
						]}
						value={r.membership_type_id ?? ''}
						onchange={(v) => (r.membership_type_id = v || null)}
					/>
				{/if}
				{#if !r.is_manual}
					<div class="flex flex-col gap-3">
						{#each [['start', m.ms_rule_from()], ['end', m.ms_rule_to()]] as [side, title] (side)}
							{@const key = side === 'start' ? 'start_anchor' : 'end_anchor'}
							{@const off = side === 'start' ? r.start_offset : r.end_offset}
							<Field.FieldSet>
								<Field.FieldLegend variant="label">{title}</Field.FieldLegend>
								<Choice
									aria-label={title}
									items={[
										...(side === 'end' ? [{ value: '', label: m.ms_rule_open() }] : []),
										...Object.entries(anchors).map(([code, text]) => ({
											value: code,
											label: text()
										}))
									]}
									value={r[key] ?? ''}
									onchange={(v) => (r[key] = (v || null) as Anchor | null)}
								/>
								<div class="flex flex-wrap items-center gap-2 text-sm">
									+
									<Input
										type="number"
										class="w-20"
										aria-label={`${title} · ${m.ms_rule_months()}`}
										bind:value={off.months}
									/>
									{m.ms_rule_months()}
									<Input
										type="number"
										class="w-20"
										aria-label={`${title} · ${m.ms_rule_days()}`}
										bind:value={off.days}
									/>
									{m.ms_rule_days()}
								</div>
							</Field.FieldSet>
						{/each}
					</div>
				{/if}
				<div class="flex flex-wrap gap-x-4 gap-y-2">
					{#each effects as f (f.key)}
						<Field.Field orientation="horizontal" class="w-auto">
							<Checkbox
								id="rule-{i}-{f.key}"
								checked={r[f.key] === true}
								onCheckedChange={(on) => (r[f.key] = on)}
							/>
							<Field.FieldLabel for="rule-{i}-{f.key}" class="font-normal">
								{f.label()}
							</Field.FieldLabel>
						</Field.Field>
					{/each}
					{#if r.is_manual}
						<Field.Field orientation="horizontal" class="w-auto">
							<Checkbox
								id="rule-{i}-ends"
								checked={r.ends_membership}
								onCheckedChange={(on) => (r.ends_membership = on)}
							/>
							<Field.FieldLabel for="rule-{i}-ends" class="font-normal">
								{m.effect_ends_membership()}
							</Field.FieldLabel>
						</Field.Field>
						{#if r.ends_membership}
							<Input
								class="w-40 font-mono"
								aria-label={m.ms_end_reason()}
								placeholder={m.ms_end_reason()}
								bind:value={r.end_reason_code}
							/>
						{/if}
					{/if}
				</div>
			</li>
		{/each}
	</ol>
	{#if error}<ErrorAlert message={error} />{/if}
	{#if saved}
		<Alert.Root>
			<CircleCheckIcon />
			<Alert.Title>{m.ms_saved()}</Alert.Title>
		</Alert.Root>
	{/if}
	{#if preview && previewed}
		<Alert.Root>
			<Alert.Title>
				{preview.changes.length === 0
					? m.ms_preview_none()
					: m.ms_preview_some({ count: preview.changes.length })}
			</Alert.Title>
			{#if preview.changes.length}
				<Alert.Description>
					<ul class="flex flex-col gap-1">
						{#each preview.changes as c (c.membership_id)}
							<li>
								{c.member_number} · {c.last_name}
								{c.first_name}:
								{c.from_code === c.to_code
									? label(c.to_code)
									: `${label(c.from_code)} → ${label(c.to_code)}`}
								{#if c.vote === 'gains'}· {m.ms_vote_gains()}{:else if c.vote === 'loses'}·
									{m.ms_vote_loses()}{/if}
							</li>
						{/each}
					</ul>
				</Alert.Description>
			{/if}
		</Alert.Root>
	{/if}
	<div class="flex flex-wrap items-center gap-2">
		<Button variant="outline" disabled={!entity || !!pending} onclick={() => send(true)}>
			{#if pending === 'preview'}<Spinner data-icon="inline-start" />{/if}
			{m.ms_preview()}
		</Button>
		<Button disabled={!previewed || !!pending} onclick={() => send(false)}>
			{#if pending === 'save'}<Spinner data-icon="inline-start" />{/if}
			{m.ms_save()}
		</Button>
		{#if !previewed}
			<span class="text-xs text-muted-foreground">{m.ms_preview_first()}</span>
		{/if}
	</div>
</PageSection>
