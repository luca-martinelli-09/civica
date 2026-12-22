<script lang="ts">
	import EllipsisIcon from '@lucide/svelte/icons/ellipsis';
	import ExternalLinkIcon from '@lucide/svelte/icons/external-link';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import Trash2Icon from '@lucide/svelte/icons/trash-2';
	import { resolve } from '$app/paths';
	import { api, UserError, type Schemas } from '#lib/api.js';
	import Chip from '#lib/components/app/chip.svelte';
	import CustomFieldInputs from '#lib/components/app/custom-field-inputs.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import FormPage from '#lib/components/app/form-page.svelte';
	import SortableList from '#lib/components/app/sortable-list.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as DropdownMenu from '#lib/components/ui/dropdown-menu/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Switch } from '#lib/components/ui/switch/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { redrawForm } from '#lib/form-view.svelte.js';
	import { kindName } from '#lib/notices.js';
	import { m } from '#lib/paraglide/messages.js';
	import { signupFields } from '#lib/signup-labels.js';
	import FamilySignupCard from '../organizzazione/family-signup-card.svelte';
	import AddItemMenu from './add-item-menu.svelte';
	import type { PageProps } from './$types';

	/** La pagina di registrazione delle famiglie: gli step, nell'ordine in cui si compilano. */
	let { data }: PageProps = $props();

	type Step = Schemas['SignupStep'];
	type Item = Schemas['SignupItem'];
	// come nel backend (`actions/signup_flow.rs`)
	const MAX_STEPS = 8;
	const MAX_ITEMS = 30;
	const MAX_TITLE = 80;
	const MAX_TEXT = 4000;

	// svelte-ignore state_referenced_locally
	let steps = $state<Step[]>(structuredClone(data.signup.flow.steps));
	let removing = $state<Step | null>(null);
	let resetting = $state(false);

	const items = $derived(steps.flatMap((s) => s.items));
	const kinds = $derived(data.signup.consent_kinds);
	const kindOf = (item: Item) =>
		item.type === 'consent' ? kinds.find((k) => k.code === item.kind) : undefined;
	/** Nella registrazione nome, cognome ed email non si tolgono. */
	const essential = (item: Item) =>
		item.type === 'field' && data.signup.essential.includes(item.field);
	const title = (step: Step) => step.title || m.family_signup_step_new();
	const typeName: Record<Item['type'], () => string> = {
		field: m.family_signup_item_field,
		custom: m.family_signup_item_custom,
		consent: m.family_signup_item_consent,
		text: m.family_signup_item_text
	};
	const definitionOf = (item: Item) =>
		item.type === 'custom'
			? data.signup.custom_fields.find((f) => f.key === item.key)?.definition
			: undefined;
	/** Un campo personalizzato con un valore fisso: chi si registra non lo vede. */
	const hidden = (item: Item) => item.type === 'custom' && item.value != null;
	function hide(item: Item) {
		const f = definitionOf(item);
		if (item.type !== 'custom' || !f) return;
		item.required = false;
		item.value =
			f.type === 'choice'
				? (f.options[0]?.code ?? '')
				: f.type === 'boolean'
					? true
					: f.type === 'multi_choice'
						? []
						: '';
	}
	/** Il valore fisso di un campo data che vale il giorno dell'invio. */
	const TODAY = '@today';
	/** Il valore fisso come lo legge e lo scrive `CustomFieldInputs`. */
	const fixedForm = (item: Item & { type: 'custom' }) => ({
		get [item.key]() {
			return item.value;
		},
		set [item.key](v: unknown) {
			item.value = v;
		}
	});
	function itemName(item: Item): string {
		switch (item.type) {
			case 'field':
				return signupFields[item.field]();
			case 'custom':
				return data.signup.custom_fields.find((f) => f.key === item.key)?.label ?? item.key;
			case 'consent':
				return kindName(kinds, item.kind);
			case 'text':
				return item.title || m.family_signup_item_text();
		}
	}

	const save = (flow: Schemas['SignupFlow'] | null) =>
		api(data.application ? '/tenant/membership-application-flow' : '/tenant/family-signup/flow', {
			method: 'PUT',
			body: { flow } satisfies Schemas['SignupFlowInput']
		});

	async function saveSteps() {
		const empty = steps.find((s) => !s.items.length);
		if (empty) throw new UserError(m.family_signup_step_empty({ name: empty.title }));
		await save({ steps });
	}

	function addStep() {
		steps.push({ id: `s${Date.now().toString(36)}`, title: '', text: null, items: [] });
	}
	const dropStep = (step: Step) => (steps = steps.filter((s) => s.id !== step.id));
	function dropItem(step: Step, item: Item) {
		step.items = step.items.filter((i) => i !== item);
	}
	function moveTo(from: Step, item: Item, to: Step) {
		dropItem(from, item);
		to.items = [...to.items, item];
	}

	const pageTitle = $derived(
		data.application ? m.membership_form_editor_title() : m.family_signup_editor_title()
	);

	// ripristinato il predefinito, la pagina si ridisegna appena i dati sono ricaricati
	let restored = false;
	$effect(() => {
		if (data.signup.customized || !restored) return;
		restored = false;
		redrawForm();
	});
</script>

<svelte:head><title>{pageTitle} · {data.site.name}</title></svelte:head>

<FormPage
	title={pageTitle}
	description={data.application ? m.membership_form_editor_hint() : m.family_signup_editor_hint()}
	value={steps}
	onsubmit={saveSteps}
>
	{#snippet header()}
		{#if data.application}
			<Button variant="outline" href={resolve('/portale/socio')} target="_blank">
				<ExternalLinkIcon data-icon="inline-start" />
				{m.membership_form_open()}
			</Button>
		{:else if data.site.family_signup}
			<Button variant="outline" href={resolve('/registrati')} target="_blank">
				<ExternalLinkIcon data-icon="inline-start" />
				{m.family_signup_open()}
			</Button>
		{/if}
	{/snippet}
	{#snippet extra()}
		{#if data.signup.customized}
			<Button variant="ghost" onclick={() => (resetting = true)}>{m.family_signup_reset()}</Button>
		{/if}
	{/snippet}

	<!-- i due moduli: la pagina si ricarica, perché gli step sono dell'uno o dell'altro -->
	<nav aria-label={m.membership_form_switch()} class="flex flex-wrap gap-1">
		{#each [false, true] as application (application)}
			<Button
				size="sm"
				variant={data.application === application ? 'secondary' : 'ghost'}
				href={application ? '?modulo=domanda' : '?'}
				data-sveltekit-reload
				aria-current={data.application === application ? 'page' : undefined}
			>
				{application ? m.membership_form_tab() : m.family_signup_tab()}
			</Button>
		{/each}
	</nav>

	{#if data.application}
		<p class="text-sm text-muted-foreground">{m.membership_form_prefill_hint()}</p>
	{:else}
		<FamilySignupCard enabled={data.site.family_signup} customize={false} />
	{/if}

	<SortableList bind:items={steps} name={title} class="gap-4 [&>li]:items-start">
		{#snippet row(step, n)}
			<Card.Root class="min-w-0 flex-1">
				<Card.Header>
					<Card.Title><h2>{m.family_signup_step_number({ n: n + 1 })}</h2></Card.Title>
					{#if steps.length > 1}
						{@const locked = step.items.some(essential)}
						{#if locked}
							<Card.Description>{m.family_signup_step_locked()}</Card.Description>
						{/if}
						<Card.Action>
							<Button
								variant="destructive"
								size="sm"
								disabled={locked}
								onclick={() => (step.items.length ? (removing = step) : dropStep(step))}
							>
								<Trash2Icon data-icon="inline-start" />
								{m.family_signup_step_delete()}
							</Button>
						</Card.Action>
					{/if}
				</Card.Header>
				<Card.Content class="flex flex-col gap-4">
					<Field.Field>
						<Field.FieldLabel for="title-{step.id}">{m.family_signup_step_title()}</Field.FieldLabel
						>
						<Input id="title-{step.id}" required maxlength={MAX_TITLE} bind:value={step.title} />
					</Field.Field>
					<Field.Field>
						<Field.FieldLabel for="text-{step.id}">{m.family_signup_step_text()}</Field.FieldLabel>
						<Textarea
							id="text-{step.id}"
							rows={2}
							maxlength={MAX_TEXT}
							bind:value={() => step.text ?? '', (v) => (step.text = v || null)}
						/>
					</Field.Field>
					{#if step.items.length}
						<SortableList
							bind:items={step.items}
							name={itemName}
							class="gap-0 divide-y rounded-lg border [&>li]:rounded-none [&>li]:px-1 [&>li]:py-1.5"
						>
							{#snippet row(item)}
								{@const name = itemName(item)}
								{@const kind = kindOf(item)}
								<div class="flex min-w-0 flex-1 flex-col gap-2">
									<div class="flex flex-wrap items-center gap-x-3 gap-y-1">
										<span class="min-w-0 text-sm font-medium break-words">{name}</span>
										<Chip tone="muted">{typeName[item.type]()}</Chip>
										{#if kind && !kind.in_force}
											<Chip tone="warning" class="shrink whitespace-normal">
												{m.family_signup_no_notice()}
											</Chip>
										{/if}
										{#if hidden(item)}
											<Chip tone="muted">{m.family_signup_item_hidden()}</Chip>
										{/if}
										{#if item.type !== 'text' && !hidden(item)}
											<label class="ml-auto flex items-center gap-2 text-sm text-muted-foreground">
												{m.family_signup_item_required()}
												<Switch
													aria-label={m.family_signup_item_required_of({ name })}
													disabled={essential(item) || kind?.required === true}
													bind:checked={
														() =>
															essential(item) || kind?.required === true || item.required === true,
														(on) => (item.required = on)
													}
												/>
											</label>
										{/if}
									</div>
									{#if item.type === 'text'}
										<Input
											aria-label={m.family_signup_text_title()}
											placeholder={m.family_signup_text_title()}
											maxlength={MAX_TITLE}
											bind:value={() => item.title ?? '', (v) => (item.title = v || null)}
										/>
										<Textarea
											aria-label={m.family_signup_text_body()}
											placeholder={m.family_signup_text_body()}
											rows={3}
											required
											maxlength={MAX_TEXT}
											bind:value={item.body}
										/>
									{/if}
									{#if item.type === 'custom' && hidden(item) && definitionOf(item)}
										{@const definition = definitionOf(item)!}
										<div class="flex flex-col gap-2">
											{#if definition.type === 'date'}
												<Field.Field orientation="horizontal">
													<Switch
														id="today-{step.id}-{item.key}"
														checked={item.value === TODAY}
														onCheckedChange={(on) => (item.value = on ? TODAY : '')}
													/>
													<Field.FieldLabel for="today-{step.id}-{item.key}" class="font-normal">
														{m.family_signup_item_today()}
													</Field.FieldLabel>
												</Field.Field>
											{/if}
											{#if item.value !== TODAY}
												<CustomFieldInputs
													fields={[{ ...definition, required: false }]}
													lists={definition.option_list_id
														? [{ id: definition.option_list_id, items: definition.options }]
														: []}
													form={fixedForm(item)}
													prefix="fixed-{step.id}"
												/>
											{/if}
											<p class="text-sm text-muted-foreground">
												{m.family_signup_item_fixed_hint()}
											</p>
										</div>
									{/if}
								</div>
								{#if steps.length > 1 || !essential(item)}
									<DropdownMenu.Root>
										<DropdownMenu.Trigger>
											{#snippet child({ props })}
												<Button
													{...props}
													variant="ghost"
													size="icon-sm"
													aria-label={m.pay_actions({ name })}
												>
													<EllipsisIcon />
												</Button>
											{/snippet}
										</DropdownMenu.Trigger>
										<DropdownMenu.Content align="end" class="w-auto">
											{#if steps.length > 1}
												<DropdownMenu.Sub>
													<DropdownMenu.SubTrigger>
														{m.family_signup_item_move()}
													</DropdownMenu.SubTrigger>
													<DropdownMenu.SubContent>
														{#each steps.filter((s) => s.id !== step.id) as to (to.id)}
															<DropdownMenu.Item
																disabled={to.items.length >= MAX_ITEMS}
																onSelect={() => moveTo(step, item, to)}
															>
																{title(to)}
															</DropdownMenu.Item>
														{/each}
													</DropdownMenu.SubContent>
												</DropdownMenu.Sub>
											{/if}
											{#if item.type === 'custom' && definitionOf(item)}
												<DropdownMenu.Item
													onSelect={() => (hidden(item) ? (item.value = null) : hide(item))}
												>
													{hidden(item) ? m.family_signup_item_show() : m.family_signup_item_hide()}
												</DropdownMenu.Item>
											{/if}
											{#if !essential(item)}
												<DropdownMenu.Item
													variant="destructive"
													onSelect={() => dropItem(step, item)}
												>
													{m.family_signup_item_remove()}
												</DropdownMenu.Item>
											{/if}
										</DropdownMenu.Content>
									</DropdownMenu.Root>
								{/if}
							{/snippet}
						</SortableList>
					{:else}
						<p class="text-sm text-muted-foreground">{m.family_signup_step_no_items()}</p>
					{/if}
					{#if step.items.length < MAX_ITEMS}
						<AddItemMenu
							settings={data.signup}
							used={items}
							onadd={(item) => (step.items = [...step.items, item])}
						/>
					{/if}
				</Card.Content>
			</Card.Root>
		{/snippet}
	</SortableList>
	<Button
		variant="outline"
		class="self-start"
		disabled={steps.length >= MAX_STEPS}
		onclick={addStep}
	>
		<PlusIcon data-icon="inline-start" />
		{m.family_signup_step_add()}
	</Button>
</FormPage>

<FormDialog
	bind:open={() => removing !== null, (o) => !o && (removing = null)}
	destructive
	title={m.family_signup_step_delete_title({ name: removing ? title(removing) : '' })}
	description={m.family_signup_step_delete_hint()}
	submitLabel={m.family_signup_step_delete()}
	onsubmit={async () => removing && dropStep(removing)}
/>
<FormDialog
	bind:open={resetting}
	destructive
	title={m.family_signup_reset_title()}
	description={m.family_signup_reset_hint()}
	submitLabel={m.family_signup_reset()}
	onsubmit={async () => {
		await save(null);
		restored = true;
	}}
/>
