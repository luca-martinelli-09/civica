<script lang="ts">
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import FormActions from '#lib/components/app/form-actions.svelte';
	import FormLayout from '#lib/components/app/form-layout.svelte';
	import FormSection from '#lib/components/app/form-section.svelte';
	import UnsavedGuard from '#lib/components/app/unsaved-guard.svelte';
	import QrCodeIcon from '@lucide/svelte/icons/qr-code';
	import { tick } from 'svelte';
	import { changed, snapshot } from '#lib/dirty.js';
	import { redrawForm } from '#lib/form-view.svelte.js';
	import { toast } from '#lib/toast.svelte.js';
	import { goto } from '$app/navigation';
	import { reload } from '#lib/reload.js';
	import { resolve } from '$app/paths';
	import { api, ApiError } from '#lib/api.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { queue, StorageError } from '#lib/register-queue.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import * as RadioGroup from '#lib/components/ui/radio-group/index.js';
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

	// la fotografia di ciò che è registrato, per sapere se ci sono modifiche (`lib/dirty.ts`)
	let saved = $state<string | null>(null);
	$effect(() => {
		let draft;
		try {
			draft = queue(data.me).draft(o.id);
		} catch {
			error = m.offline_storage_error();
		}
		const attendance = new Map(draft?.attendances?.map((a) => [a.person_id, a.status]));
		chosen =
			draft?.state ??
			o.state ??
			d.states.find((s) => s.counts_as_held)?.code ??
			d.states[0]?.code ??
			'';
		marks = Object.fromEntries(
			d.roster.map((p) => [
				p.person_id,
				attendance.get(p.person_id) ?? p.status ?? (p.notified ? excused : present) ?? ''
			])
		);
		content = { ...((draft?.content ?? d.content) as Content) };
		note = draft?.private_note ?? d.private_note ?? '';
		tick().then(() => (saved = snapshot([chosen, marks, content, note])));
	});
	const dirty = $derived(changed(saved, [chosen, marks, content, note]));
	// una lezione ancora da registrare, o con presenze dal QR, si salva anche così com'è
	const pending = $derived(!o.state || d.roster.some((p) => p.checked_in));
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

	// il QR vale da mezz'ora prima dell'inizio alla fine, come nel server
	const qrOpen = $derived(
		d.can_record &&
			Date.now() > Date.parse(o.starts_at) - 30 * 60_000 &&
			Date.now() < Date.parse(o.ends_at)
	);

	let confirmation = $state<Confirmation | null>(null);
	const grant = (p: { person_id: string; first_name: string; last_name: string }) =>
		(confirmation = {
			title: m.register_grant(),
			detail: `${p.first_name} ${p.last_name}`,
			action: m.register_grant(),
			run: () =>
				api(`/occurrences/${o.id}/recovery-grants`, {
					method: 'POST',
					body: { person_id: p.person_id }
				})
		});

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
			const outcome = await queue(data.me).record(o.id, {
				state: chosen,
				attendances: held
					? // la nota della presenza (scritta dalla scheda dell'iscrizione) resta
						d.roster.map((p) => ({
							person_id: p.person_id,
							status: marks[p.person_id],
							note: p.note
						}))
					: [],
				content: Object.fromEntries(
					Object.entries(content).filter(([, v]) => typeof v === 'string' && v.trim())
				),
				private_note: note
			});
			// inviata si resta sulla lezione, coi dati ricaricati
			if (outcome === 'sent') {
				toast(m.saved());
				await reload();
				saved = snapshot([chosen, marks, content, note]);
				busy = false;
				return;
			}
			// rimasta sul telefono: si torna alla settimana, dove l'elenco lo dice
			saved = null;
			const day = new Date(o.starts_at).toLocaleDateString('sv');
			const url = resolve('/(app)/registro');
			// eslint-disable-next-line svelte/no-navigation-without-resolve -- url viene da resolve()
			await goto(`${url}?giorno=${day}`, { invalidateAll: true });
		} catch (e) {
			error =
				e instanceof ApiError
					? [e.message, e.detail].filter(Boolean).join(' · ')
					: e instanceof StorageError
						? m.offline_storage_error()
						: m.error_internal();
			busy = false;
		}
	}
</script>

<svelte:head><title>{o.offer_name} · {m.register_title()} · {data.site.name}</title></svelte:head>

<FormLayout
	title={[o.offer_name, o.pupil_name].filter(Boolean).join(' · ')}
	description={[when, o.space_name, o.staff_name].filter(Boolean).join(' · ')}
	crumbs={[{ label: m.register_title(), href: resolve('/(app)/registro') }]}
>
	{#snippet header()}
		{#if o.origin === 'extra'}
			<Badge variant="outline">{m.extra_badge()}</Badge>
			{#if d.can_record && !o.state}
				<Button variant="ghost" size="sm" onclick={() => (removing = true)}
					>{m.extra_remove()}</Button
				>
			{/if}
		{/if}
		{#if qrOpen}
			<Button variant="outline" size="sm" href={resolve('/(app)/registro/[id]/qr', { id: o.id })}>
				<QrCodeIcon data-icon="inline-start" />{m.qr_show()}
			</Button>
		{/if}
		{#if d.recovers}
			<Button
				variant="outline"
				size="sm"
				href={resolve('/(app)/registro/[id]', { id: d.recovers })}
			>
				{m.recovery_of()}
			</Button>
		{/if}
		{#each d.recovered_by as r (r)}
			<Button variant="outline" size="sm" href={resolve('/(app)/registro/[id]', { id: r })}>
				{m.recovery_open()}
			</Button>
		{/each}
	{/snippet}

	{#if d.can_record && d.open_credits > 0}
		<RecoveryCard occurrence={o} credits={d.open_credits} />
	{/if}

	<form class="flex flex-col gap-4" onsubmit={save}>
		<fieldset disabled={!d.can_record} class="contents">
			<FormSection title={m.register_state()} columns={1}>
				<RadioGroup.Root bind:value={chosen} class="grid gap-1 sm:grid-cols-2">
					{#each d.states as s (s.code)}
						<label class="flex min-h-11 items-center gap-3 rounded-md border px-3 text-sm">
							<RadioGroup.Item value={s.code} />
							{s.label}
						</label>
					{/each}
				</RadioGroup.Root>
			</FormSection>

			{#if held}
				<FormSection
					title={m.register_attendance()}
					description={d.roster.some((p) => p.checked_in)
						? m.qr_confirm_hint()
						: m.register_attendance_hint()}
					columns={1}
				>
					{#if d.roster.length === 0}
						<EmptyState title={m.register_nobody()} />
					{:else}
						<ul class="flex flex-col divide-y rounded-md border">
							{#each d.roster as p (p.person_id)}
								<li class="flex min-h-12 flex-wrap items-center gap-x-3 gap-y-2 px-3 py-2">
									<span class="flex min-w-48 flex-1 flex-col">
										<span class="break-words">{p.first_name} {p.last_name}</span>
										<span class="flex flex-wrap gap-1">
											<DocumentLight light={p.document_light} />
											{#if p.checked_in}<Badge variant="outline">{m.qr_badge()}</Badge>{/if}
											{#if p.notified}<Badge variant="outline">{m.register_notified()}</Badge>{/if}
											{#if p.recovery === 'open'}<Badge variant="secondary"
													>{m.register_recovery_open()}</Badge
												>
											{:else if d.can_grant && marks[p.person_id] !== present}
												<Button
													variant="link"
													size="sm"
													class="h-auto px-0"
													onclick={() => grant(p)}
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
				</FormSection>
			{/if}

			<FormSection title={m.register_content()} columns={1}>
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
			</FormSection>
		</fieldset>

		{#if error}<ErrorAlert message={error} />{/if}
		{#if d.can_record}
			<FormActions
				pending={busy}
				clean={!dirty && !pending}
				submitLabel={m.register_save()}
				oncancel={redrawForm}
			/>
		{:else}
			<p class="text-sm text-muted-foreground">{m.register_read_only()}</p>
		{/if}
	</form>
</FormLayout>

<UnsavedGuard dirty={dirty && !busy} />

<FormDialog
	bind:open={removing}
	title={m.extra_remove()}
	description={m.extra_remove_hint()}
	submitLabel={m.extra_remove()}
	destructive
	onsubmit={remove}
/>

<ConfirmDialog bind:confirmation />
