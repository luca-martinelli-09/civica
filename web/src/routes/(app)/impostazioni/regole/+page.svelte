<script lang="ts">
	import PersonPicker from '#lib/components/person/person-picker.svelte';
	import CircleCheckIcon from '@lucide/svelte/icons/circle-check';
	import CircleXIcon from '@lucide/svelte/icons/circle-x';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import ChecksCard from './checks-card.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	let text = $state(
		JSON.stringify(
			{
				all: [
					{ field: 'person.age', op: 'gte', value: 14 },
					{ field: 'person.is_minor', op: 'eq', value: true }
				]
			},
			null,
			2
		)
	);
	let person = $state<Schemas['PersonRow'] | null>(null);
	let outcome = $state<Schemas['ConditionResult'] | null>(null);
	let error = $state<string | null>(null);
	let pending = $state(false);

	const kindLabel: Record<string, () => string> = {
		number: m.field_type_number,
		bool: m.field_type_boolean,
		date: m.field_type_date,
		text: m.field_type_text,
		text_list: m.rules_kind_list
	};
	const codeLabel: Record<string, () => string> = {
		shape: m.rules_error_shape,
		field_unknown: m.rules_error_field,
		op_not_allowed: m.rules_error_op,
		value_type: m.rules_error_value,
		param_missing: m.rules_error_param,
		param_unknown: m.rules_error_param_unknown
	};

	async function check() {
		error = null;
		outcome = null;
		let condition: unknown;
		try {
			condition = text.trim() ? JSON.parse(text) : null;
		} catch {
			error = m.rules_json_invalid();
			return;
		}
		pending = true;
		try {
			outcome = await api<Schemas['ConditionResult']>('/conditions/person/check', {
				method: 'POST',
				body: { condition, person_id: person?.id ?? null } as Schemas['ConditionCheck']
			});
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		} finally {
			pending = false;
		}
	}
</script>

<svelte:head>
	<title>{m.nav_rules()} · {m.app_name()}</title>
</svelte:head>

<header class="flex flex-col gap-1">
	<h1 class="text-2xl leading-tight font-semibold tracking-tight">{m.nav_rules()}</h1>
	<p class="max-w-3xl text-sm text-muted-foreground">{m.rules_description()}</p>
</header>

<div class="grid max-w-5xl gap-4 lg:grid-cols-[1fr_20rem]">
	<Card.Root>
		<Card.Header>
			<Card.Title><h2>{m.rules_try()}</h2></Card.Title>
			<Card.Description>{m.rules_try_description()}</Card.Description>
		</Card.Header>
		<Card.Content class="flex flex-col gap-4">
			<Field.Field>
				<Field.FieldLabel for="rule-json">{m.rules_condition()}</Field.FieldLabel>
				<Textarea id="rule-json" rows={10} class="font-mono text-xs" bind:value={text} />
			</Field.Field>
			<PersonPicker id="rule-person" label={m.rules_person()} bind:person />
			<Button class="self-start" disabled={pending} onclick={check}>
				{#if pending}<Spinner data-icon="inline-start" />{/if}
				{person ? m.rules_check_person() : m.rules_check()}
			</Button>

			{#if error}<ErrorAlert message={error} />{/if}
			{#if outcome?.error}
				<ErrorAlert
					title={m.rules_invalid()}
					message={`${outcome.error.path || '—'}: ${codeLabel[outcome.error.code]?.() ?? outcome.error.code}`}
				/>
			{:else if outcome}
				<Alert.Root>
					{#if outcome.result === false}<CircleXIcon />{:else}<CircleCheckIcon />{/if}
					<Alert.Title>
						{outcome.result == null
							? m.rules_valid()
							: outcome.result
								? m.rules_true()
								: m.rules_false()}
					</Alert.Title>
					{#if outcome.result != null}
						<Alert.Description>
							<pre class="w-full overflow-x-auto text-xs">{JSON.stringify(
									outcome.facts,
									null,
									2
								)}</pre>
						</Alert.Description>
					{/if}
				</Alert.Root>
			{/if}
		</Card.Content>
	</Card.Root>

	<Card.Root>
		<Card.Header>
			<Card.Title><h2>{m.rules_fields()}</h2></Card.Title>
		</Card.Header>
		<Card.Content>
			<ul class="flex flex-col gap-2 text-sm">
				{#each data.catalog.fields as f (f.field)}
					<li class="flex flex-wrap items-center gap-1">
						<code class="text-xs">{f.field}</code>
						<Badge variant="outline">{kindLabel[f.kind]?.() ?? f.kind}</Badge>
						{#if f.param}<Badge variant="secondary">params.{f.param}</Badge>{/if}
					</li>
				{/each}
			</ul>
		</Card.Content>
	</Card.Root>
</div>

<div class="max-w-5xl">
	<ChecksCard checks={data.checks} reasons={codeLabel} />
</div>
