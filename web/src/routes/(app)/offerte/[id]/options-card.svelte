<script lang="ts">
	import { invalidateAll } from '$app/navigation';
	import CircleCheckIcon from '@lucide/svelte/icons/circle-check';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import XIcon from '@lucide/svelte/icons/x';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import ChoiceSelect from '#lib/components/app/choice.svelte';
	import { m } from '#lib/paraglide/messages.js';

	let { offer, options }: { offer: string; options: Schemas['OfferOption'][] } = $props();

	// in modifica il supplemento si scrive in euro
	type Choice = Omit<Schemas['Choice'], 'price_cents'> & { price: string };
	type Option = Omit<Schemas['OfferOption'], 'choices'> & { choices: Choice[] };

	// eslint-disable-next-line svelte/prefer-writable-derived -- opzioni e scelte si modificano campo per campo
	let draft = $state<Option[]>([]);
	$effect.pre(() => {
		draft = options.map((o) => ({
			...o,
			choices: o.choices.map((c) => ({
				...c,
				price: c.price_cents ? (c.price_cents / 100).toFixed(2) : ''
			}))
		}));
	});
	let saved = $state(false);
	let error = $state<string | null>(null);

	const blankChoice = (): Choice => ({
		code: '',
		label: '',
		price: '',
		capacity: null,
		parent: null,
		min_consecutive: null,
		in_group_lessons: true
	});

	async function save() {
		error = null;
		saved = false;
		try {
			await api(`/offers/${offer}/options`, {
				method: 'PUT',
				body: {
					options: draft.map((o) => ({
						...o,
						per_choice_of: o.per_choice_of || null,
						choices: o.choices.map(({ price, ...c }) => ({
							...c,
							capacity: c.capacity ? Number(c.capacity) : null,
							parent: c.parent || null,
							min_consecutive:
								o.per_choice_of && Number(c.min_consecutive) >= 2
									? Number(c.min_consecutive)
									: null,
							price_cents: Math.round(Number(price.replace(',', '.') || 0) * 100)
						}))
					}))
				} satisfies Schemas['OptionsInput']
			});
			saved = true;
			await invalidateAll();
		} catch (e) {
			error =
				e instanceof ApiError
					? `${e.message}${e.detail ? ` ${e.detail}` : ''}`
					: m.error_internal();
		}
	}

	const parentChoices = (o: Option) => draft.find((p) => p.code === o.per_choice_of)?.choices ?? [];
</script>

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.options_title()}</h2></Card.Title>
		<Card.Description>{m.options_description()}</Card.Description>
	</Card.Header>
	<Card.Content class="flex flex-col gap-3">
		{#each draft as o, i (i)}
			<fieldset class="flex flex-col gap-3 rounded-md border p-3">
				<legend class="sr-only">{o.label || o.code}</legend>
				<div class="flex flex-wrap items-center gap-2">
					<Input
						class="w-36 font-mono"
						aria-label={m.states_code()}
						placeholder={m.states_code()}
						bind:value={o.code}
					/>
					<Input
						class="min-w-40 flex-1"
						aria-label={m.states_label()}
						placeholder={m.states_label()}
						bind:value={o.label}
					/>
					<Button
						variant="ghost"
						size="icon"
						aria-label={m.options_remove({ label: o.label || o.code })}
						onclick={() => (draft = draft.filter((_, j) => j !== i))}
					>
						<XIcon />
					</Button>
				</div>
				<div class="flex flex-wrap items-end gap-3">
					<Field.Field class="w-24">
						<Field.FieldLabel for="opt-{i}-min">{m.options_min()}</Field.FieldLabel>
						<Input id="opt-{i}-min" type="number" min="0" bind:value={o.min_choices} />
					</Field.Field>
					<Field.Field class="w-24">
						<Field.FieldLabel for="opt-{i}-max">{m.options_max()}</Field.FieldLabel>
						<Input id="opt-{i}-max" type="number" min="1" bind:value={o.max_choices} />
					</Field.Field>
					<Field.Field class="w-56">
						<Field.FieldLabel for="opt-{i}-per">{m.options_per_choice()}</Field.FieldLabel>
						<ChoiceSelect
							id="opt-{i}-per"
							items={[
								{ value: '', label: m.options_none() },
								...draft
									.filter((p) => p !== o && p.code)
									.map((p) => ({ value: p.code, label: p.label || p.code }))
							]}
							value={o.per_choice_of ?? ''}
							onchange={(v) => (o.per_choice_of = v || null)}
						/>
					</Field.Field>
					{#if o.per_choice_of}
						<label class="flex min-h-9 items-center gap-2 text-sm">
							<Checkbox bind:checked={o.no_repeat} />
							{m.options_no_repeat()}
						</label>
					{/if}
				</div>
				<ul class="flex flex-col gap-2">
					{#each o.choices as c, j (j)}
						<li class="flex flex-wrap items-center gap-2">
							<Input
								class="w-32 font-mono"
								aria-label={m.states_code()}
								placeholder={m.states_code()}
								bind:value={c.code}
							/>
							<Input
								class="min-w-32 flex-1"
								aria-label={m.states_label()}
								placeholder={m.states_label()}
								bind:value={c.label}
							/>
							<Input
								class="w-24"
								type="number"
								min="1"
								aria-label={m.offers_capacity()}
								placeholder={m.offers_capacity()}
								bind:value={c.capacity}
							/>
							<Input
								class="w-28"
								inputmode="decimal"
								aria-label={m.options_price()}
								placeholder={m.options_price()}
								bind:value={c.price}
							/>
							<label
								class="flex min-h-9 items-center gap-1.5 text-xs"
								title={m.options_group_hint()}
							>
								<Checkbox
									checked={c.in_group_lessons !== false}
									onCheckedChange={(on) => (c.in_group_lessons = on === true)}
								/>
								{m.options_group()}
							</label>
							{#if o.per_choice_of}
								<ChoiceSelect
									class="w-40"
									aria-label={m.options_parent()}
									items={[
										{ value: '', label: `${m.options_parent()}…` },
										...parentChoices(o).map((p) => ({ value: p.code, label: p.label || p.code }))
									]}
									value={c.parent ?? ''}
									onchange={(v) => (c.parent = v || null)}
								/>
								<Input
									class="w-28"
									type="number"
									min="2"
									aria-label={m.options_min_consecutive()}
									placeholder={m.options_min_consecutive()}
									title={m.options_min_consecutive_hint()}
									bind:value={c.min_consecutive}
								/>
							{/if}
							<Button
								variant="ghost"
								size="icon"
								aria-label={m.options_choice_remove({ label: c.label || c.code })}
								onclick={() => (o.choices = o.choices.filter((_, k) => k !== j))}
							>
								<XIcon />
							</Button>
						</li>
					{/each}
				</ul>
				<Button
					variant="outline"
					size="sm"
					class="w-fit"
					onclick={() => (o.choices = [...o.choices, blankChoice()])}
				>
					<PlusIcon data-icon="inline-start" />
					{m.options_choice_add()}
				</Button>
			</fieldset>
		{/each}
		<Button
			variant="outline"
			class="w-fit"
			onclick={() =>
				(draft = [
					...draft,
					{
						code: '',
						label: '',
						min_choices: 1,
						max_choices: 1,
						per_choice_of: null,
						no_repeat: false,
						choices: [blankChoice()]
					}
				])}
		>
			<PlusIcon data-icon="inline-start" />
			{m.options_add()}
		</Button>
		{#if error}<ErrorAlert message={error} />{/if}
		{#if saved}
			<Alert.Root>
				<CircleCheckIcon />
				<Alert.Title>{m.options_saved()}</Alert.Title>
			</Alert.Root>
		{/if}
	</Card.Content>
	<Card.Footer>
		<Button onclick={save}>{m.options_save()}</Button>
	</Card.Footer>
</Card.Root>
