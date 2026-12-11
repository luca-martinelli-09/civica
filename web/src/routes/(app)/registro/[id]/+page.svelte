<script lang="ts">
	import Crumbs from '#lib/components/app/crumbs.svelte';
	import { goto, invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, ApiError } from '#lib/api.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { record } from '#lib/register-queue.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import * as RadioGroup from '#lib/components/ui/radio-group/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import RecoveryCard from './recovery-card.svelte';
	import DocumentLight from '#lib/components/person/document-light.svelte';
	import type { PageProps } from './$types';

	/**
	 * Una lezione da registrare dallo smartphone: già pronta come svolta e con tutti presenti, si
	 * cambiano solo le eccezioni e si salva.
	 */
	let { data }: PageProps = $props();
	const d = $derived(data.detail);
	const o = $derived(d.occurrence);

	type Content = { topic?: string; homework?: string; family_note?: string };
	const present = $derived(
		d.attendance_states.find((s) => s.counts_as_present)?.code ?? d.attendance_states[0]?.code
	);
	// chi ha avvisato dell'assenza parte come giustificato
	const excused = $derived(
		d.attendance_states.find((s) => s.code === 'justified')?.code ??
			d.attendance_states.find((s) => !s.counts_as_present)?.code
	);
	let chosen = $state('');
	let marks = $state<Record<string, string>>({});
	let content = $state<Content>({});
	let note = $state('');
	let error = $state<string | null>(null);
	let busy = $state(false);

	$effect(() => {
		chosen = o.state ?? d.states.find((s) => s.counts_as_held)?.code ?? d.states[0]?.code ?? '';
		marks = Object.fromEntries(
			d.roster.map((p) => [p.person_id, p.status ?? (p.notified ? excused : present) ?? ''])
		);
		content = { ...(d.content as Content) };
		note = d.private_note ?? '';
	});
	const held = $derived(d.states.find((s) => s.code === chosen)?.counts_as_held ?? true);
	const when = $derived(
		new Intl.DateTimeFormat(getLocale(), {
			weekday: 'long',
			day: 'numeric',
			month: 'long',
			hour: '2-digit',
			minute: '2-digit'
		}).formatRange(new Date(o.starts_at), new Date(o.ends_at))
	);

	async function grant(person: string) {
		error = null;
		try {
			await api(`/occurrences/${o.id}/recovery-grants`, {
				method: 'POST',
				body: { person_id: person }
			});
			await invalidateAll();
		} catch (e) {
			error =
				e instanceof ApiError
					? [e.message, e.detail].filter(Boolean).join(' · ')
					: m.error_internal();
		}
	}

	// una lezione fuori calendario inserita per sbaglio si toglie finché non è registrata
	let removing = $state(false);
	async function remove() {
		await api(`/occurrences/${o.id}`, { method: 'DELETE' });
		const url = resolve('/(app)/registro');
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- url viene da resolve()
		await goto(`${url}?giorno=${new Date(o.starts_at).toLocaleDateString('sv')}`);
	}

	async function save(event: SubmitEvent) {
		event.preventDefault();
		busy = true;
		error = null;
		try {
			// senza rete la registrazione resta sul telefono e l'elenco lo dice
			await record(o.id, {
				state: chosen,
				attendances: held
					? d.roster.map((p) => ({ person_id: p.person_id, status: marks[p.person_id] }))
					: [],
				content: Object.fromEntries(
					Object.entries(content).filter(([, v]) => typeof v === 'string' && v.trim())
				),
				private_note: note
			});
			// si torna alla settimana della lezione
			const day = new Date(o.starts_at).toLocaleDateString('sv');
			const url = resolve('/(app)/registro');
			// eslint-disable-next-line svelte/no-navigation-without-resolve -- url viene da resolve()
			await goto(`${url}?giorno=${day}`, { invalidateAll: true });
		} catch (e) {
			error =
				e instanceof ApiError
					? [e.message, e.detail].filter(Boolean).join(' · ')
					: m.error_internal();
			busy = false;
		}
	}
</script>

<svelte:head><title>{o.offer_name} · {m.register_title()} · {m.app_name()}</title></svelte:head>

<header class="flex flex-col gap-2">
	<Crumbs
		items={[{ label: m.register_title(), href: resolve('/(app)/registro') }]}
		current={[o.offer_name, o.pupil_name].filter(Boolean).join(' · ')}
	/>
	<h1 class="type-page">
		{[o.offer_name, o.pupil_name].filter(Boolean).join(' · ')}
	</h1>
	{#if o.origin === 'extra'}
		<div class="flex flex-wrap items-center gap-2">
			<Badge variant="outline">{m.extra_badge()}</Badge>
			{#if d.can_record && !o.state}
				<Button variant="ghost" size="sm" onclick={() => (removing = true)}
					>{m.extra_remove()}</Button
				>
			{/if}
		</div>
	{/if}
	<p class="text-muted-foreground first-letter:uppercase">
		{[when, o.space_name, o.staff_name].filter(Boolean).join(' · ')}
	</p>
	{#if d.recovers}
		<Button
			variant="link"
			class="self-start px-0"
			href={resolve('/(app)/registro/[id]', { id: d.recovers })}
		>
			{m.recovery_of()}
		</Button>
	{/if}
	{#each d.recovered_by as r (r)}
		<Button
			variant="link"
			class="self-start px-0"
			href={resolve('/(app)/registro/[id]', { id: r })}
		>
			{m.recovery_open()}
		</Button>
	{/each}
</header>

{#if d.can_record && d.open_credits > 0}
	<div><RecoveryCard occurrence={o} credits={d.open_credits} /></div>
{/if}

<form class="flex flex-col gap-4" onsubmit={save}>
	<fieldset disabled={!d.can_record} class="contents">
		<Card.Root>
			<Card.Header><Card.Title><h2>{m.register_state()}</h2></Card.Title></Card.Header>
			<Card.Content>
				<RadioGroup.Root bind:value={chosen} class="grid gap-1 sm:grid-cols-2">
					{#each d.states as s (s.code)}
						<label class="flex min-h-11 items-center gap-3 rounded-md border px-3 text-sm">
							<RadioGroup.Item value={s.code} />
							{s.label}
						</label>
					{/each}
				</RadioGroup.Root>
			</Card.Content>
		</Card.Root>

		{#if held}
			<Card.Root>
				<Card.Header>
					<Card.Title><h2>{m.register_attendance()}</h2></Card.Title>
					<Card.Description>{m.register_attendance_hint()}</Card.Description>
				</Card.Header>
				<Card.Content>
					{#if d.roster.length === 0}
						<p class="text-sm text-muted-foreground">{m.register_nobody()}</p>
					{:else}
						<ul class="flex flex-col divide-y rounded-md border">
							{#each d.roster as p (p.person_id)}
								<li class="flex min-h-12 flex-wrap items-center gap-x-3 gap-y-2 px-3 py-2">
									<span class="flex min-w-48 flex-1 flex-col">
										<span class="break-words">{p.first_name} {p.last_name}</span>
										<span class="flex flex-wrap gap-1">
											<DocumentLight light={p.document_light} />
											{#if p.notified}<Badge variant="outline">{m.register_notified()}</Badge>{/if}
											{#if p.recovery === 'open'}<Badge variant="secondary"
													>{m.register_recovery_open()}</Badge
												>
											{:else if d.can_grant && marks[p.person_id] !== present}
												<Button
													variant="link"
													size="sm"
													class="h-auto px-0"
													onclick={() => grant(p.person_id)}
												>
													{m.register_grant()}
												</Button>
											{/if}
										</span>
									</span>
									{#if d.attendance_states.length <= 4}
										<!-- pochi stati: pulsanti affiancati da toccare, al posto della tendina -->
										<fieldset class="flex w-full gap-1 sm:w-auto">
											<legend class="sr-only">{p.first_name} {p.last_name}</legend>
											{#each d.attendance_states as st (st.code)}
												<label
													class="flex min-h-11 flex-1 cursor-pointer items-center justify-center rounded-md border px-3 text-sm font-medium has-checked:border-primary has-checked:bg-primary has-checked:text-primary-foreground has-focus-visible:ring-[3px] has-focus-visible:ring-ring sm:flex-none"
												>
													<input
														type="radio"
														class="sr-only"
														name="att-{p.person_id}"
														value={st.code}
														checked={marks[p.person_id] === st.code}
														onchange={() => (marks[p.person_id] = st.code)}
													/>
													{st.label}
												</label>
											{/each}
										</fieldset>
									{:else}
										<Choice
											class="w-44"
											aria-label={`${p.first_name} ${p.last_name}`}
											items={d.attendance_states.map((s) => ({ value: s.code, label: s.label }))}
											bind:value={() => marks[p.person_id] ?? '', (v) => (marks[p.person_id] = v)}
										/>
									{/if}
								</li>
							{/each}
						</ul>
					{/if}
				</Card.Content>
			</Card.Root>
		{/if}

		<Card.Root>
			<Card.Header><Card.Title><h2>{m.register_content()}</h2></Card.Title></Card.Header>
			<Card.Content>
				<Field.FieldGroup>
					<Field.Field>
						<Field.FieldLabel for="topic">{m.register_topic()}</Field.FieldLabel>
						<Input id="topic" bind:value={content.topic} />
					</Field.Field>
					<Field.Field>
						<Field.FieldLabel for="homework">{m.register_homework()}</Field.FieldLabel>
						<Textarea id="homework" rows={2} bind:value={content.homework} />
					</Field.Field>
					<Field.Field>
						<Field.FieldLabel for="family-note">{m.register_family_note()}</Field.FieldLabel>
						<Textarea id="family-note" rows={2} bind:value={content.family_note} />
					</Field.Field>
					{#if d.can_record}
						<Field.Field>
							<Field.FieldLabel for="private-note">{m.register_private_note()}</Field.FieldLabel>
							<Textarea id="private-note" rows={2} bind:value={note} />
							<Field.FieldDescription>{m.register_private_hint()}</Field.FieldDescription>
						</Field.Field>
					{/if}
				</Field.FieldGroup>
			</Card.Content>
		</Card.Root>
	</fieldset>

	{#if error}<ErrorAlert message={error} />{/if}
	{#if d.can_record}
		<Button type="submit" size="lg" class="w-full sm:w-auto sm:self-start" disabled={busy}>
			{#if busy}<Spinner data-icon="inline-start" />{/if}
			{m.register_save()}
		</Button>
	{:else}
		<p class="text-sm text-muted-foreground">{m.register_read_only()}</p>
	{/if}
</form>

<FormDialog
	bind:open={removing}
	title={m.extra_remove()}
	description={m.extra_remove_hint()}
	submitLabel={m.extra_remove()}
	destructive
	onsubmit={remove}
/>
