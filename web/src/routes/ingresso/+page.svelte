<script lang="ts">
	import { onMount, tick } from 'svelte';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import ScanResult from '#lib/components/checkin/scan-result.svelte';
	import QrCamera from '#lib/components/qr-camera.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import {
		check,
		codeOf,
		device,
		fromList,
		load,
		save as store,
		type Offline
	} from '#lib/checkin-offline.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	/**
	 * Ingresso dei volontari: col codice d'accesso ricevuto dalla segreteria, senza account, si
	 * controllano le prenotazioni di oggi di una lista. Se la lista lo permette restano sul
	 * telefono, e senza rete il controllo continua lì: i passaggi partono quando la rete torna.
	 */
	let { data }: PageProps = $props();

	let access = $state('');
	let saved = $state<Offline | null>(null);
	const desk = $derived(saved?.desk ?? null);
	let result = $state<Schemas['ScanResult'] | null>(null);
	let offline = $state(false);
	let code = $state('');
	let error = $state<string | null>(null);
	let busy = $state(false);
	let input = $state<HTMLInputElement | null>(null);

	function keep(next: Offline | null) {
		saved = next;
		store(next);
	}

	/** Apre l'ingresso col codice e, se si può, scarica le prenotazioni di oggi per lavorare senza rete. */
	async function open() {
		const body = { access_code: access } satisfies Schemas['VolunteerAccess'];
		const d = await api<Schemas['VolunteerDesk']>('/public/checkin', { method: 'POST', body });
		const bookings = d.allow_offline
			? fromList(
					await api<Schemas['OfflineBooking'][]>('/public/checkin/bookings', {
						method: 'POST',
						body
					})
				)
			: {};
		const queue = saved?.access === access ? saved.queue : [];
		keep({ access, desk: d, bookings, queue });
		offline = false;
	}

	/** Carica i passaggi fatti senza rete; se la rete manca ancora si riprova dopo. */
	let flushing = false;
	async function flush() {
		const sent = saved?.queue ?? [];
		if (!saved || sent.length === 0 || flushing) return;
		flushing = true;
		try {
			await api<Schemas['SyncResult']>('/public/checkin/sync', {
				method: 'POST',
				body: {
					access_code: saved.access,
					device_id: device(),
					scans: sent
				} satisfies Schemas['SyncInput']
			});
			keep({ ...saved, queue: saved.queue.slice(sent.length) });
		} catch {
			// resta in coda
		} finally {
			flushing = false;
		}
	}

	async function enter(e: SubmitEvent) {
		e.preventDefault();
		busy = true;
		error = null;
		try {
			await open();
			await flush();
		} catch (err) {
			error =
				err instanceof ApiError && err.status === 401
					? m.volunteer_access_invalid()
					: err instanceof ApiError
						? err.message
						: m.volunteer_no_network();
		} finally {
			busy = false;
		}
	}

	async function scan(ticket: string) {
		if (!saved) return;
		busy = true;
		error = null;
		try {
			const d = await api<Schemas['VolunteerDesk']>('/public/checkin', {
				method: 'POST',
				body: { access_code: saved.access, code: ticket } satisfies Schemas['VolunteerScan']
			});
			result = d.scan ?? null;
			const known = saved.bookings[codeOf(ticket)];
			keep({
				...saved,
				desk: d,
				bookings: known
					? { ...saved.bookings, [codeOf(ticket)]: { ...known, passed: true } }
					: saved.bookings
			});
			offline = false;
			await flush();
		} catch (e) {
			if (e instanceof ApiError && e.status === 401) {
				await flush();
				leave();
				error = m.volunteer_access_invalid();
			} else if (e instanceof ApiError) {
				error = e.message;
			} else if (saved.desk.allow_offline) {
				const local = check(saved, ticket, new Date());
				keep(local.state);
				result = local.result;
				offline = true;
			} else {
				error = m.volunteer_no_network();
			}
		} finally {
			busy = false;
		}
	}

	function leave() {
		result = null;
		// i passaggi non ancora caricati non si perdono: si esce solo a coda vuota
		if (saved?.queue.length) {
			error = m.volunteer_pending_leave();
			return;
		}
		keep(null);
	}

	onMount(() => {
		saved = load();
		access = saved?.access ?? '';
		if (saved) {
			open()
				.then(flush)
				.catch((e) => {
					if (e instanceof ApiError && e.status === 401) {
						flush().then(leave);
						error = m.volunteer_access_invalid();
					} else if (!(e instanceof ApiError)) {
						offline = true;
					}
				});
		}
		const online = () => {
			offline = false;
			flush();
		};
		addEventListener('online', online);
		return () => removeEventListener('online', online);
	});

	async function submit(e: SubmitEvent) {
		e.preventDefault();
		// il campo si svuota subito: si può già scrivere il codice successivo
		const read = code;
		code = '';
		await scan(read);
		await tick();
		input?.focus();
	}

	const until = (iso: string) =>
		new Date(iso).toLocaleTimeString(getLocale(), { hour: '2-digit', minute: '2-digit' });
</script>

<svelte:head>
	<title>{m.volunteer_title()} · {data.site.name}</title>
	<meta name="robots" content="noindex" />
</svelte:head>

<div class="min-h-dvh bg-background">
	<main class="mx-auto flex max-w-md flex-col gap-4 px-4 py-6">
		{#if !desk}
			<Card.Root>
				<Card.Header>
					<Card.Description>{data.site.name}</Card.Description>
					<Card.Title><h1 class="text-xl">{m.volunteer_title()}</h1></Card.Title>
					<Card.Description>{m.volunteer_hint()}</Card.Description>
				</Card.Header>
				<Card.Content>
					<form class="flex flex-col gap-3" onsubmit={enter}>
						<Field.Field>
							<Field.FieldLabel for="access">{m.volunteer_access_code()}</Field.FieldLabel>
							<Input
								id="access"
								class="font-mono uppercase"
								autocomplete="off"
								required
								bind:value={access}
							/>
						</Field.Field>
						{#if error}<ErrorAlert message={error} />{/if}
						<Button type="submit" disabled={busy}>{m.volunteer_enter()}</Button>
					</form>
				</Card.Content>
			</Card.Root>
		{:else}
			<header class="flex items-start justify-between gap-2">
				<div class="flex flex-col">
					<h1 class="text-xl font-[650]">{desk.space_name}</h1>
					<span class="text-muted-foreground">
						{desk.list_name} · {m.volunteer_until({ time: until(desk.valid_until) })}
					</span>
				</div>
				<Button variant="ghost" size="sm" onclick={leave}>{m.volunteer_leave()}</Button>
			</header>
			{#if offline || saved?.queue.length}
				<div class="flex flex-wrap items-center gap-2 text-sm">
					{#if offline}<Badge variant="outline">{m.volunteer_offline()}</Badge>{/if}
					{#if saved?.queue.length}
						<Badge variant="secondary">{m.volunteer_pending({ count: saved.queue.length })}</Badge>
					{/if}
				</div>
			{/if}
			<p class="text-4xl font-[650] tabular-nums">
				{desk.passed}
				<span class="text-base font-normal text-muted-foreground">{m.volunteer_passed()}</span>
			</p>
			<form class="flex gap-2" onsubmit={submit}>
				<Input
					aria-label={m.checkin_ticket_code()}
					class="h-12 font-mono text-lg uppercase"
					autocomplete="off"
					required
					bind:ref={input}
					bind:value={code}
				/>
				<Button type="submit" class="h-12" disabled={busy}>{m.checkin_check()}</Button>
			</form>
			<QrCamera onscan={scan} {busy} />
			{#if error}<ErrorAlert message={error} />{/if}
			{#if result}<ScanResult {result} />{/if}
		{/if}
	</main>
</div>
