<script lang="ts">
	import { tick } from 'svelte';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import MailCheckIcon from '@lucide/svelte/icons/mail-check';
	import { api, ApiError } from '#lib/api.js';
	import AuthCard from '#lib/components/auth/auth-card.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { clearFieldError, clearFieldErrors, formError, markFields } from '#lib/field-errors.js';
	import { m } from '#lib/paraglide/messages.js';
	import {
		emptySignup,
		fieldValue,
		missingFields,
		signupBody,
		signupControlId,
		stepWith
	} from '#lib/signup.js';
	import StepFields from './step-fields.svelte';
	import type { PageProps } from './$types';

	/**
	 * Registrazione di una famiglia, uno step alla volta (quelli scelti dall'ente): arriva per email
	 * il link per scegliere la password, e solo allora i dati si scrivono sulla scheda.
	 */
	let { data }: PageProps = $props();
	const steps = $derived(data.steps);
	/** Da `/tesseramento`: gli stessi step, coi testi di chi vuole diventare socio. */
	const membership = $derived(page.route.id === '/tesseramento');
	const title = $derived(membership ? m.membership_signup_title() : m.signup_family_title());

	// svelte-ignore state_referenced_locally
	let form = $state(emptySignup(data.steps));
	let at = $state(0);
	let sentTo = $state<string | null>(null);
	let pending = $state(false);
	let error = $state<string | null>(null);
	let element = $state<HTMLFormElement>();
	/** I campi con un errore sotto, col valore sbagliato. */
	let wrong = $state.raw<[string, string | undefined][]>([]);
	const remember = (fields: string[]) => (wrong = fields.map((f) => [f, fieldValue(form, f)]));
	// l'errore si toglie appena il campo cambia, anche se a scriverlo è «Calcola»
	$effect(() => {
		for (const [field, value] of wrong)
			if (fieldValue(form, field) !== value) clearFieldError(signupControlId(field));
	});

	const step = $derived(steps[at]);
	const last = $derived(at === steps.length - 1);
	const items = $derived(steps.flatMap((s) => s.items));
	const manyEntities = $derived(
		new Set(items.flatMap((i) => (i.type === 'consent' ? i.notices.map((n) => n.entity_name) : [])))
			.size > 1
	);
	const anyRequired = $derived(
		step?.items.some((i) =>
			i.type === 'custom' ? i.definition.required : 'required' in i && i.required
		)
	);

	/** Va allo step e mette il fuoco sul suo titolo, per chi non vede la pagina cambiare. */
	async function go(to: number) {
		error = null;
		if (element) clearFieldErrors(element);
		at = to;
		await tick();
		element?.querySelector<HTMLElement>('[data-step-title]')?.focus();
		window.scrollTo({ top: 0 });
	}

	/** Cosa non va nello step, visto dal browser. */
	function problems(): [string, string][] {
		const missing = missingFields(step, form).map((f): [string, string] => [
			f,
			f.startsWith('consents.')
				? m.error_family_signup_consent_required()
				: m.signup_family_required()
		]);
		const email = element?.querySelector<HTMLInputElement>('#email');
		return email?.validity.typeMismatch
			? [...missing, ['email', m.error_person_email_invalid()]]
			: missing;
	}

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		if (!element) return;
		clearFieldErrors(element);
		error = null;
		const found = problems();
		if (found.length) {
			const texts = found.map(([f, text]): [string, string] => [signupControlId(f), text]);
			markFields(element, texts).marked[0]?.focus();
			remember(found.map(([f]) => f));
			return;
		}
		if (!last) return go(at + 1);
		pending = true;
		try {
			const body = signupBody(steps, form);
			await api('/public/family-signup', { method: 'POST', body });
			sentTo = body.email;
		} catch (e) {
			await showError(e);
		} finally {
			pending = false;
		}
	}

	/** Gli errori dell'API riportano allo step del primo campo sbagliato. */
	async function showError(e: unknown) {
		if (e instanceof ApiError && e.fields) {
			const there = stepWith(steps, Object.keys(e.fields));
			if (there >= 0 && there !== at) await go(there);
			remember(Object.keys(e.fields));
			const codes = Object.entries(e.fields).map(([f, code]) => [signupControlId(f), code]);
			e = new ApiError(e.status, e.code, e.detail, Object.fromEntries(codes));
		}
		if (element) error = formError(e, element);
	}
</script>

<svelte:head><title>{title} · {data.site.name}</title></svelte:head>

<AuthCard
	wide={steps.length > 0 && !sentTo}
	{title}
	description={!data.site.family_signup
		? m.signup_family_closed({ name: data.site.name })
		: at === 0 || sentTo
			? membership
				? m.membership_signup_description({ name: data.site.name })
				: m.signup_family_description({ name: data.site.name })
			: undefined}
>
	{#if sentTo}
		<Alert.Root>
			<MailCheckIcon />
			<Alert.Title>{m.email_request_sent_title()}</Alert.Title>
			<Alert.Description>
				<p class="wrap-anywhere">{m.signup_family_sent({ email: sentTo })}</p>
				<p>{m.signup_family_sent_data()}</p>
				{#if membership}<p>{m.membership_signup_next()}</p>{/if}
			</Alert.Description>
		</Alert.Root>
	{:else if step}
		<form
			id="family-signup"
			class="flex flex-col gap-5"
			novalidate
			bind:this={element}
			onsubmit={submit}
		>
			{#if steps.length > 1}
				<div class="flex flex-col gap-2">
					<p class="text-sm text-muted-foreground">
						{m.signup_family_step({ step: at + 1, total: steps.length })}
					</p>
					<div class="h-1 overflow-hidden rounded-full bg-muted" aria-hidden="true">
						<div
							class="h-full rounded-full bg-primary transition-[width] motion-reduce:transition-none"
							style:width="{((at + 1) / steps.length) * 100}%"
						></div>
					</div>
				</div>
			{/if}
			<div class="flex flex-col gap-1">
				<h2 class="type-section outline-none" tabindex="-1" data-step-title>{step.title}</h2>
				{#if step.text}
					<p class="text-sm break-words whitespace-pre-line text-muted-foreground">{step.text}</p>
				{/if}
			</div>
			{#if error}<ErrorAlert message={error} />{/if}
			{#key step.id}
				<StepFields {step} {manyEntities} bind:form />
			{/key}
			{#if anyRequired}
				<p class="text-xs text-muted-foreground">{m.signup_family_required_hint()}</p>
			{/if}
		</form>
	{/if}
	{#snippet footer()}
		{#if step && !sentTo}
			<div class="flex w-full gap-2">
				{#if at > 0}
					<Button variant="outline" class="flex-1" disabled={pending} onclick={() => go(at - 1)}>
						{m.portal_previous()}
					</Button>
				{/if}
				<Button type="submit" form="family-signup" class="flex-1" disabled={pending}>
					{#if pending}<Spinner data-icon="inline-start" />{/if}
					{last ? m.signup_family_submit() : m.portal_next()}
				</Button>
			</div>
		{/if}
		<Button variant="link" href={resolve('/login')}>{m.signup_family_have_account()}</Button>
	{/snippet}
</AuthCard>
