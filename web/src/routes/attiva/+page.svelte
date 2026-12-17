<script lang="ts">
	import { resolve } from '$app/paths';
	import CircleCheckIcon from '@lucide/svelte/icons/circle-check';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import PlatformLogo from '#lib/components/app/platform-logo.svelte';
	import * as Card from '#lib/components/ui/card/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Attivazione self-service di un ente nuovo: in prova, con il suo amministratore. */
	const SLUG = '[a-z0-9][a-z0-9-]{1,28}[a-z0-9]';
	const TAX_CODE = '[0-9]{11}';
	let form = $state({
		name: '',
		slug: '',
		legal_form: 'aps',
		tax_code: '',
		first_name: '',
		last_name: '',
		email: '',
		password: '',
		accept_dpa: false,
		profile: ''
	});
	const profiles: [string, () => string][] = [
		['', m.signup_profile_none],
		['sport', m.signup_profile_sport],
		['banda', m.signup_profile_banda],
		['aps', m.signup_profile_aps],
		['oratorio', m.signup_profile_oratorio]
	];
	let error = $state<string | null>(null);
	let pending = $state(false);
	let done = $state<Schemas['Signup'] | null>(null);
	let touched = $state(false);
	// l'indirizzo si propone dal nome finché non lo si cambia a mano
	$effect(() => {
		if (!touched) {
			form.slug = form.name
				.toLowerCase()
				.normalize('NFD')
				.replace(/[̀-ͯ]/g, '')
				.replace(/[^a-z0-9]+/g, '-')
				.replace(/^-|-$/g, '')
				.slice(0, 30);
		}
	});
	async function submit(e: SubmitEvent) {
		e.preventDefault();
		error = null;
		pending = true;
		try {
			done = await api<Schemas['Signup']>('/platform/signup', {
				method: 'POST',
				body: form satisfies Schemas['SignupInput']
			});
		} catch (err) {
			error =
				err instanceof ApiError
					? [err.message, err.detail].filter(Boolean).join(' · ')
					: m.error_internal();
		} finally {
			pending = false;
		}
	}
	const forms: [string, string][] = [
		['aps', 'APS'],
		['asd', 'ASD'],
		['ssd', 'SSD'],
		['odv', 'ODV'],
		['ets', 'ETS'],
		['other', m.signup_other()]
	];
</script>

<svelte:head><title>{m.signup_title()}</title></svelte:head>

<div class="min-h-dvh bg-background">
	<main class="mx-auto flex max-w-xl flex-col gap-6 px-4 py-10">
		<PlatformLogo full class="h-12 self-start" />
		<header class="flex flex-col gap-1">
			<h1 class="type-page">{m.signup_title()}</h1>
			<p class="text-muted-foreground">{m.signup_description()}</p>
		</header>
		{#if done}
			<Alert.Root>
				<CircleCheckIcon />
				<Alert.Title>{m.signup_done()}</Alert.Title>
				<Alert.Description>
					<p>{m.signup_done_hint()}</p>
					<Button class="mt-2" href={done.login_url}>{m.signup_go()}</Button>
				</Alert.Description>
			</Alert.Root>
		{:else}
			<Card.Root>
				<Card.Content>
					<form class="flex flex-col gap-4" onsubmit={submit}>
						<Field.FieldGroup>
							<Field.Field>
								<Field.FieldLabel for="su-name">{m.signup_name()}</Field.FieldLabel>
								<Input id="su-name" required bind:value={form.name} />
							</Field.Field>
							<Field.Field>
								<Field.FieldLabel for="su-slug">{m.signup_slug()}</Field.FieldLabel>
								<Input
									id="su-slug"
									required
									pattern={SLUG}
									bind:value={form.slug}
									oninput={() => (touched = true)}
								/>
								<Field.FieldDescription
									>{m.signup_slug_hint({ slug: form.slug || '…' })}</Field.FieldDescription
								>
							</Field.Field>
							<Field.Field>
								<Field.FieldLabel for="su-profile">{m.signup_profile()}</Field.FieldLabel>
								<Choice
									id="su-profile"
									items={profiles.map(([code, label]) => ({ value: code, label: label() }))}
									bind:value={form.profile}
								/>
								<Field.FieldDescription>{m.signup_profile_hint()}</Field.FieldDescription>
							</Field.Field>
							<div class="grid gap-4 sm:grid-cols-2">
								<Field.Field>
									<Field.FieldLabel for="su-form">{m.signup_legal_form()}</Field.FieldLabel>
									<Choice
										id="su-form"
										items={forms.map(([code, label]) => ({ value: code, label }))}
										bind:value={form.legal_form}
									/>
								</Field.Field>
								<Field.Field>
									<Field.FieldLabel for="su-cf">{m.signup_tax_code()}</Field.FieldLabel>
									<Input
										id="su-cf"
										required
										inputmode="numeric"
										pattern={TAX_CODE}
										bind:value={form.tax_code}
									/>
								</Field.Field>
								<Field.Field>
									<Field.FieldLabel for="su-first">{m.signup_first_name()}</Field.FieldLabel>
									<Input
										id="su-first"
										required
										autocomplete="given-name"
										bind:value={form.first_name}
									/>
								</Field.Field>
								<Field.Field>
									<Field.FieldLabel for="su-last">{m.signup_last_name()}</Field.FieldLabel>
									<Input
										id="su-last"
										required
										autocomplete="family-name"
										bind:value={form.last_name}
									/>
								</Field.Field>
							</div>
							<Field.Field>
								<Field.FieldLabel for="su-email">{m.login_email()}</Field.FieldLabel>
								<Input
									id="su-email"
									type="email"
									required
									autocomplete="email"
									bind:value={form.email}
								/>
							</Field.Field>
							<Field.Field>
								<Field.FieldLabel for="su-password">{m.login_password()}</Field.FieldLabel>
								<Input
									id="su-password"
									type="password"
									required
									minlength={12}
									autocomplete="new-password"
									bind:value={form.password}
								/>
								<Field.FieldDescription>{m.signup_password_hint()}</Field.FieldDescription>
							</Field.Field>
							<label class="flex items-start gap-3 text-sm">
								<Checkbox bind:checked={form.accept_dpa} class="mt-0.5" />
								<span
									>{m.signup_dpa()}
									<a
										class="underline"
										href={resolve('/legale/[doc]', { doc: 'dpa' })}
										target="_blank"
										rel="noopener">{m.signup_read_dpa()}</a
									>
									·
									<a
										class="underline"
										href={resolve('/legale/[doc]', { doc: 'termini' })}
										target="_blank"
										rel="noopener">{m.signup_read_terms()}</a
									></span
								>
							</label>
						</Field.FieldGroup>
						{#if error}<ErrorAlert message={error} />{/if}
						<Button type="submit" disabled={pending || !form.accept_dpa}>
							{#if pending}<Spinner data-icon="inline-start" />{/if}
							{m.signup_submit()}
						</Button>
					</form>
				</Card.Content>
			</Card.Root>
		{/if}
	</main>
</div>
