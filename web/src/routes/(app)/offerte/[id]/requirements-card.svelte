<script lang="ts">
	import PlusIcon from '@lucide/svelte/icons/plus';
	import XIcon from '@lucide/svelte/icons/x';
	import { api, ApiError, UserError, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import SearchChoice from '#lib/components/app/search-choice.svelte';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { severityLabel, severityVariant } from '#lib/severity.js';

	let { offer, requirements }: { offer: string; requirements: Schemas['Requirement'][] } = $props();

	const severities = ['info', 'warn', 'approval', 'waitlist', 'block'];
	const label = (s: string) =>
		s === 'waitlist' ? m.enrollment_status_waitlisted() : severityLabel(s);

	type Row = {
		code: string;
		name: string;
		category?: string | null;
		severity: string;
		condition: string;
		/** Regola scritta al posto della condizione. */
		script: string | null;
		preview?: Schemas['RulePreviewRow'][] | string;
	};
	const SCRIPT_EXAMPLE =
		'count("laboratorio", "Danza") == 0 or consecutive("laboratorio", "Danza") >= 2';
	const ALWAYS = { all: [] } as unknown as Schemas['Requirement']['condition'];
	let open = $state(false);
	let rows = $state<Row[]>([]);

	// le regole d'accesso più comuni, senza scrivere la condizione
	let offers = $state<Schemas['Offer'][]>([]);
	let other = $state('');
	const add = (code: string, name: string, condition: unknown) =>
		(rows = [
			...rows,
			{ code, name, severity: 'block', condition: JSON.stringify(condition, null, 2), script: null }
		]);
	function onlyMembers() {
		add('soci', m.requirements_members_name(), {
			field: 'person.is_member',
			op: 'eq',
			value: true
		});
	}
	function onlyEnrolled(code: string) {
		const o = offers.find((x) => x.code === code);
		if (!o) return;
		add(`iscritti-${code}`.slice(0, 40), m.requirements_enrolled_name({ offer: o.name }), {
			field: 'person.enrolled_offers',
			op: 'contains',
			value: code
		});
		other = '';
	}

	async function tryRule(r: Row) {
		try {
			r.preview = await api<Schemas['RulePreviewRow'][]>(`/offers/${offer}/rule-preview`, {
				method: 'POST',
				body: { script: r.script ?? '' } satisfies Schemas['RulePreviewInput']
			});
		} catch (e) {
			r.preview =
				e instanceof ApiError
					? [e.message, e.detail].filter(Boolean).join(' ')
					: m.error_internal();
		}
	}

	async function edit() {
		offers = (await api<Schemas['Offer'][]>('/offers')).filter((o) => o.id !== offer);
		rows = requirements
			.filter((r) => !r.from_type)
			.map((r) => ({
				...r,
				severity: r.severity ?? 'warn',
				condition: JSON.stringify(r.script ? ALWAYS : r.condition, null, 2),
				script: r.script ?? null
			}));
		open = true;
	}

	function save() {
		let parsed: Schemas['Requirement'][];
		try {
			parsed = rows.map(({ code, name, category, severity, condition, script }, i) =>
				script !== null
					? { code, name, category, severity, script, condition: ALWAYS, sort: i + 1 }
					: {
							code,
							name,
							category,
							severity,
							script: null,
							condition: JSON.parse(condition),
							sort: i + 1
						}
			);
		} catch {
			return Promise.reject(new UserError(m.checks_json_invalid()));
		}
		return api(`/offers/${offer}/requirements`, {
			method: 'PUT',
			body: { requirements: parsed } satisfies Schemas['RequirementsInput']
		});
	}
</script>

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.requirements_title()}</h2></Card.Title>
		<Card.Description>{m.requirements_description()}</Card.Description>
	</Card.Header>
	{#if requirements.length > 0}
		<Card.Content>
			<ul class="flex flex-col divide-y rounded-md border">
				{#each requirements as r (r.code)}
					<li class="flex flex-wrap items-center gap-2 px-3 py-2 text-sm">
						<span class="flex-1 font-medium">{r.name}</span>
						{#if r.from_type}<Badge variant="outline">{m.requirements_from_type()}</Badge>{/if}
						<Badge variant={severityVariant(r.severity ?? 'warn')}
							>{label(r.severity ?? 'warn')}</Badge
						>
					</li>
				{/each}
			</ul>
		</Card.Content>
	{/if}
	<Card.Footer>
		<Button variant="outline" onclick={edit}>{m.tpl_edit()}</Button>
	</Card.Footer>
</Card.Root>

<FormDialog bind:open title={m.requirements_title()} onsubmit={save}>
	<Field.FieldGroup>
		{#each rows as r, i (i)}
			<fieldset class="flex flex-col gap-2 rounded-md border p-3">
				<legend class="sr-only">{r.name || r.code}</legend>
				<div class="flex gap-2">
					<Input
						class="w-28 font-mono"
						aria-label={m.states_code()}
						placeholder={m.states_code()}
						bind:value={r.code}
					/>
					<Input
						class="flex-1"
						aria-label={m.checks_name()}
						placeholder={m.checks_name()}
						bind:value={r.name}
					/>
					<Button
						variant="ghost"
						size="icon"
						aria-label={m.ms_rule_remove({ label: r.name })}
						onclick={() => (rows = rows.filter((_, j) => j !== i))}
					>
						<XIcon />
					</Button>
				</div>
				<Choice
					aria-label={m.checks_severity()}
					items={severities.map((s) => ({ value: s, label: label(s) }))}
					bind:value={r.severity}
				/>
				<Choice
					size="sm"
					class="w-fit"
					aria-label={m.requirements_kind()}
					items={[
						{ value: 'condition', label: m.requirements_kind_condition() },
						{ value: 'script', label: m.requirements_kind_script() }
					]}
					value={r.script === null ? 'condition' : 'script'}
					onchange={(v) => (r.script = v === 'script' ? (r.script ?? '') : null)}
				/>
				{#if r.script === null}
					<Textarea
						rows={4}
						class="font-mono text-xs"
						aria-label={m.checks_condition()}
						spellcheck={false}
						bind:value={r.condition}
					/>
				{:else}
					<Textarea
						rows={3}
						class="font-mono text-xs"
						aria-label={m.requirements_kind_script()}
						placeholder={SCRIPT_EXAMPLE}
						spellcheck={false}
						bind:value={r.script}
					/>
					<p class="text-xs text-muted-foreground">{m.requirements_script_hint()}</p>
					<Button variant="outline" size="sm" class="w-fit" onclick={() => tryRule(r)}>
						{m.requirements_try()}
					</Button>
					{#if typeof r.preview === 'string'}
						<p class="text-sm text-destructive">{r.preview}</p>
					{:else if r.preview}
						{#if r.preview.length === 0}
							<p class="text-sm text-muted-foreground">{m.requirements_try_none()}</p>
						{:else}
							<ul class="flex flex-col divide-y rounded-md border text-sm">
								{#each r.preview as p, k (k)}
									<li class="flex flex-wrap items-center gap-2 px-3 py-1.5">
										<span class="flex-1">
											<span class="font-medium">{p.person_name}</span>
											<span class="block text-xs text-muted-foreground">{p.choices}</span>
										</span>
										<Badge variant={p.holds ? 'secondary' : 'destructive'}>
											{p.error
												? m.requirements_try_error()
												: p.holds
													? m.requirements_try_ok()
													: m.requirements_try_fails()}
										</Badge>
									</li>
								{/each}
							</ul>
						{/if}
					{/if}
				{/if}
			</fieldset>
		{/each}
		<Button
			variant="outline"
			class="w-fit"
			onclick={() =>
				(rows = [
					...rows,
					{
						code: '',
						name: '',
						severity: 'warn',
						condition: '{"field": "person.age", "op": "lte", "value": 14}',
						script: null
					}
				])}
		>
			<PlusIcon data-icon="inline-start" />
			{m.ms_rule_add()}
		</Button>
		<Field.FieldSet>
			<Field.FieldLegend variant="label">{m.requirements_presets()}</Field.FieldLegend>
			<Field.FieldDescription>{m.requirements_presets_hint()}</Field.FieldDescription>
			<div class="flex flex-wrap items-center gap-2">
				<Button variant="outline" size="sm" onclick={onlyMembers}>
					{m.requirements_members_name()}
				</Button>
				<SearchChoice
					class="w-72"
					aria-label={m.requirements_enrolled_pick()}
					placeholder={m.requirements_enrolled_pick()}
					items={offers.flatMap((o) =>
						o.code ? [{ value: o.code, label: o.name, hint: o.code }] : []
					)}
					bind:value={other}
					onchange={onlyEnrolled}
				/>
			</div>
		</Field.FieldSet>
	</Field.FieldGroup>
</FormDialog>
