<script lang="ts">
	import { invalidateAll } from '$app/navigation';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import PersonPicker from '#lib/components/person/person-picker.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	/** Tutela dei minori: responsabile, codice di condotta e chi non l'ha ancora accettato. */
	let { data }: PageProps = $props();

	let error = $state<string | null>(null);
	const day = (d: string) => new Date(d).toLocaleDateString(getLocale(), { dateStyle: 'medium' });
	const reasons: Record<string, () => string> = {
		staff: m.safeguarding_reason_staff,
		member: m.safeguarding_reason_member
	};

	// responsabile
	let entity = $state('');
	let officerOpen = $state(false);
	let person = $state<Schemas['PersonRow'] | null>(null);
	let officer = $state({ email: '', public: true });
	function appoint(e: Schemas['EntitySafeguarding']) {
		entity = e.legal_entity_id;
		person = null;
		officer = { email: '', public: e.officer?.public ?? true };
		officerOpen = true;
	}
	const saveOfficer = () =>
		api(`/legal-entities/${entity}/safeguarding-officer`, {
			method: 'PUT',
			body: {
				person_id: person?.id ?? '',
				contact_email: officer.email || null,
				public: officer.public
			} satisfies Schemas['OfficerInput']
		});

	// codice di condotta
	let codeOpen = $state(false);
	let code = $state({ title: '', body: '', renew: 12 as number | null });
	function newVersion(e: Schemas['EntitySafeguarding']) {
		entity = e.legal_entity_id;
		code = {
			title: e.code?.title ?? m.safeguarding_code_default_title(),
			body: e.code?.body ?? '',
			renew: e.code ? (e.code.renew_months ?? null) : 12
		};
		codeOpen = true;
	}
	const publish = () =>
		api(`/legal-entities/${entity}/conduct-codes`, {
			method: 'POST',
			body: {
				title: code.title,
				body: code.body,
				renew_months: code.renew || null
			} satisfies Schemas['ConductCodeInput']
		});

	async function onPaper(person: string, code: string) {
		error = null;
		try {
			await api(`/persons/${person}/conduct-acceptance`, {
				method: 'POST',
				body: { conduct_code_id: code } satisfies Schemas['AcceptanceInput']
			});
			await invalidateAll();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}
</script>

<svelte:head><title>{m.safeguarding_title()} · {m.app_name()}</title></svelte:head>

<header class="flex flex-col gap-1">
	<h1 class="text-2xl leading-tight font-semibold tracking-tight">{m.safeguarding_title()}</h1>
	<p class="max-w-3xl text-sm text-muted-foreground">{m.safeguarding_description()}</p>
</header>

{#if error}<ErrorAlert message={error} />{/if}

{#each data.entities as e (e.legal_entity_id)}
	<section class="flex flex-col gap-4">
		{#if data.entities.length > 1}<h2 class="text-lg font-[650]">{e.legal_entity_name}</h2>{/if}
		<div class="grid gap-4 lg:grid-cols-2">
			<Card.Root>
				<Card.Header>
					<Card.Title><h3>{m.safeguarding_officer()}</h3></Card.Title>
					<Card.Description>{m.safeguarding_officer_hint()}</Card.Description>
					<Card.Action>
						<Button size="sm" variant="outline" onclick={() => appoint(e)}>
							{e.officer ? m.safeguarding_change_officer() : m.safeguarding_appoint()}
						</Button>
					</Card.Action>
				</Card.Header>
				<Card.Content class="text-sm">
					{#if e.officer}
						<p class="font-medium">{e.officer.person_name}</p>
						<p class="text-muted-foreground">
							{e.officer.contact_email ?? m.safeguarding_no_contact()} · {m.safeguarding_since({
								date: day(e.officer.valid_from)
							})}
						</p>
						{#if e.officer.public}
							<Badge variant="secondary" class="mt-2">{m.safeguarding_public()}</Badge>
						{/if}
					{:else}
						<p class="text-muted-foreground">{m.safeguarding_no_officer()}</p>
					{/if}
				</Card.Content>
			</Card.Root>

			<Card.Root>
				<Card.Header>
					<Card.Title><h3>{m.safeguarding_code()}</h3></Card.Title>
					<Card.Description>{m.safeguarding_code_hint()}</Card.Description>
					<Card.Action>
						<Button size="sm" variant="outline" onclick={() => newVersion(e)}>
							{e.code ? m.safeguarding_new_version() : m.safeguarding_publish()}
						</Button>
					</Card.Action>
				</Card.Header>
				<Card.Content class="text-sm">
					{#if e.code}
						<p class="font-medium">{e.code.title}</p>
						<p class="text-muted-foreground">
							{m.safeguarding_version({ version: e.code.version, date: day(e.code.published_on) })}
							·
							{e.code.renew_months
								? m.safeguarding_renew_every({ months: e.code.renew_months })
								: m.safeguarding_no_renew()}
						</p>
					{:else}
						<p class="text-muted-foreground">{m.safeguarding_no_code()}</p>
					{/if}
				</Card.Content>
			</Card.Root>
		</div>

		{#if e.code}
			<Card.Root>
				<Card.Header>
					<Card.Title>
						<h3>{m.safeguarding_pending({ count: e.pending.length })}</h3>
					</Card.Title>
					<Card.Description>{m.safeguarding_pending_hint()}</Card.Description>
				</Card.Header>
				<Card.Content>
					{#if e.pending.length === 0}
						<p class="text-sm text-muted-foreground">{m.safeguarding_all_accepted()}</p>
					{:else}
						<Table.Root>
							<Table.Header>
								<Table.Row>
									<Table.Head>{m.safeguarding_person()}</Table.Head>
									<Table.Head>{m.safeguarding_why()}</Table.Head>
									<Table.Head>{m.safeguarding_last_accepted()}</Table.Head>
									<Table.Head><span class="sr-only">{m.safeguarding_on_paper()}</span></Table.Head>
								</Table.Row>
							</Table.Header>
							<Table.Body>
								{#each e.pending as p (p.person_id)}
									<Table.Row>
										<Table.Cell class="font-medium">{p.person_name}</Table.Cell>
										<Table.Cell>
											<div class="flex flex-wrap gap-1">
												{#each p.reasons as r (r)}
													<Badge variant="outline">{reasons[r]?.() ?? r}</Badge>
												{/each}
											</div>
										</Table.Cell>
										<Table.Cell class="text-muted-foreground">
											{p.last_accepted_at ? day(p.last_accepted_at) : '—'}
										</Table.Cell>
										<Table.Cell class="text-right">
											<Button
												size="sm"
												variant="ghost"
												onclick={() => onPaper(p.person_id, e.code!.id)}
											>
												{m.safeguarding_on_paper()}
											</Button>
										</Table.Cell>
									</Table.Row>
								{/each}
							</Table.Body>
						</Table.Root>
					{/if}
				</Card.Content>
			</Card.Root>
		{/if}
	</section>
{/each}

<FormDialog bind:open={officerOpen} title={m.safeguarding_officer()} onsubmit={saveOfficer}>
	<Field.FieldGroup>
		<PersonPicker id="sg-person" label={m.safeguarding_person()} bind:person />
		<Field.Field>
			<Field.FieldLabel for="sg-email">{m.safeguarding_contact()}</Field.FieldLabel>
			<Input id="sg-email" type="email" bind:value={officer.email} />
			<Field.FieldDescription>{m.safeguarding_contact_hint()}</Field.FieldDescription>
		</Field.Field>
		<label class="flex min-h-11 items-center gap-3 text-sm">
			<Checkbox bind:checked={officer.public} />
			{m.safeguarding_public_hint()}
		</label>
	</Field.FieldGroup>
</FormDialog>

<FormDialog
	bind:open={codeOpen}
	title={m.safeguarding_code()}
	description={m.safeguarding_publish_hint()}
	onsubmit={publish}
>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="cc-title">{m.safeguarding_code_title()}</Field.FieldLabel>
			<Input id="cc-title" required bind:value={code.title} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="cc-body">{m.safeguarding_code_body()}</Field.FieldLabel>
			<Textarea id="cc-body" rows={10} required bind:value={code.body} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="cc-renew">{m.safeguarding_renew()}</Field.FieldLabel>
			<Input id="cc-renew" type="number" min="1" bind:value={code.renew} />
			<Field.FieldDescription>{m.safeguarding_renew_hint()}</Field.FieldDescription>
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>
