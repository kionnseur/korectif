/**
 * Korectif — Application JavaScript Frontend
 * Correction orthographique en temps réel
 */

(function () {
    'use strict';

    // ─── Éléments DOM ───
    const inputText = document.getElementById('input-text');
    const correctedText = document.getElementById('corrected-text');
    const correctionsList = document.getElementById('corrections-list');
    const correctionsCount = document.getElementById('corrections-count');
    const charCount = document.getElementById('char-count');
    const wordCount = document.getElementById('word-count');
    const errorCount = document.getElementById('error-count');
    const languageSelect = document.getElementById('language');

    // ─── État ───
    let debounceTimer = null;
    let currentCorrections = [];
    let currentAbortController = null;
    let requestVersion = 0; // compteur monotone pour ignorer les réponses tardives
    const DEBOUNCE_MS = 300;

    // ─── WebSocket ───
    let ws = null;
    let wsReady = false;
    let wsVersion = 0;
    let wsReconnectTimer = null;
    const WS_RECONNECT_MS = 3000;

    function connectWebSocket() {
        if (ws && (ws.readyState === WebSocket.OPEN || ws.readyState === WebSocket.CONNECTING)) {
            return;
        }
        const protocol = location.protocol === 'https:' ? 'wss:' : 'ws:';
        ws = new WebSocket(`${protocol}//${location.host}/ws/check`);

        ws.onopen = function () {
            wsReady = true;
            clearTimeout(wsReconnectTimer);
        };

        ws.onmessage = function (event) {
            try {
                const data = JSON.parse(event.data);
                if (data.error) {
                    console.warn('WS erreur:', data.error);
                    return;
                }
                currentCorrections = data.corrections;
                displayCorrectedText(inputText.value, data.corrections);
                displayCorrections(data.corrections);
                updateErrorCount(data.error_count);
            } catch (e) {
                console.warn('WS parse error:', e);
            }
        };

        ws.onclose = function () {
            wsReady = false;
            // Reconnexion automatique
            wsReconnectTimer = setTimeout(connectWebSocket, WS_RECONNECT_MS);
        };

        ws.onerror = function () {
            wsReady = false;
        };
    }

    // ─── Initialisation ───
    function init() {
        inputText.addEventListener('input', onTextInput);
        inputText.addEventListener('paste', onTextPaste);
        languageSelect.addEventListener('change', () => checkText());

        // Boutons copier
        document.getElementById('copy-input').addEventListener('click', () => {
            copyToClipboard(inputText.value, 'copy-input');
        });
        document.getElementById('copy-corrected').addEventListener('click', () => {
            const el = document.getElementById('corrected-text');
            const text = el ? el.innerText : '';
            copyToClipboard(text, 'copy-corrected');
        });

        loadLanguages();
        connectWebSocket();
    }

    // ─── Charger les langues disponibles ───
    async function loadLanguages() {
        try {
            const response = await fetch('/api/languages');
            const languages = await response.json();
            languageSelect.innerHTML = '';
            languages.forEach(lang => {
                const option = document.createElement('option');
                option.value = lang.code;
                option.textContent = lang.name;
                languageSelect.appendChild(option);
            });
        } catch (e) {
            console.warn('Impossible de charger les langues:', e);
        }
    }

    // ─── Événements ───
    function onTextInput() {
        updateStats();
        clearTimeout(debounceTimer);
        debounceTimer = setTimeout(checkText, DEBOUNCE_MS);
    }

    function onTextPaste() {
        // Petit délai pour que la valeur du textarea soit mise à jour
        setTimeout(() => {
            updateStats();
            checkText();
        }, 50);
    }

    // ─── Mise à jour des statistiques ───
    function updateStats() {
        const text = inputText.value;
        const chars = text.length;
        const words = text.trim() === '' ? 0 : text.trim().split(/\s+/).length;

        charCount.textContent = `${chars} car.`;
        wordCount.textContent = `${words} mots`;
    }

    // ─── Appel API de vérification ───
    async function checkText() {
        const text = inputText.value;

        if (text.trim() === '') {
            clearCorrections();
            correctedText.innerHTML = '<p class="placeholder-text">Le texte corrigé apparaîtra ici.</p>';
            return;
        }

        // Normaliser les apostrophes typographiques ' en ' pour le backend
        const normalizedText = text.replace(/\u2019/g, "'");

        const payload = JSON.stringify({
            text: normalizedText,
            language: languageSelect.value
        });

        // Préférer WebSocket si disponible
        if (wsReady && ws && ws.readyState === WebSocket.OPEN) {
            ws.send(payload);
            return;
        }

        // Fallback HTTP
        // Annuler toute requête en cours
        if (currentAbortController) {
            currentAbortController.abort();
        }
        currentAbortController = new AbortController();
        const thisVersion = ++requestVersion;

        try {
            const response = await fetch('/api/check', {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: payload,
                signal: currentAbortController.signal
            });

            // Si une requête plus récente a été lancée entre temps, ignorer cette réponse
            if (thisVersion !== requestVersion) return;

            if (!response.ok) throw new Error(`HTTP ${response.status}`);

            const data = await response.json();
            currentCorrections = data.corrections;

            displayCorrectedText(text, data.corrections);
            displayCorrections(data.corrections);
            updateErrorCount(data.error_count);

        } catch (error) {
            if (error.name === 'AbortError') return; // requête annulée, c'est normal
            console.error('Erreur lors de la vérification:', error);
        }
    }

    // ─── Afficher le texte corrigé avec surlignage ───
    function displayCorrectedText(text, corrections) {
        if (corrections.length === 0) {
            correctedText.innerHTML = `<div class="text-ok">${escapeHtml(text)}</div>`;
            return;
        }

        // Trier par position
        const sorted = [...corrections].sort((a, b) => a.start - b.start);
        let html = '';
        let lastEnd = 0;

        // On doit travailler en bytes pour Rust, mais JS utilise des caractères
        // On convertit les positions byte en positions caractère
        const encoder = new TextEncoder();
        const bytes = encoder.encode(text);

        sorted.forEach((correction, index) => {
            // Convertir les positions byte en positions dans le string JS
            const beforeBytes = bytes.slice(0, correction.start);
            const corrBytes = bytes.slice(correction.start, correction.end);
            const decoder = new TextDecoder();
            const beforeText = decoder.decode(beforeBytes);
            const corrText = decoder.decode(corrBytes);
            const charStart = beforeText.length;
            const charEnd = charStart + corrText.length;

            // Texte avant l'erreur
            if (charStart > lastEnd) {
                html += escapeHtml(text.substring(lastEnd, charStart));
            }

            // Le type CSS
            const typeClass = `error-${correction.correction_type}`;

            // L'erreur surlignée
            html += `<span class="error-highlight ${typeClass}" 
                           data-index="${index}" 
                           title="${escapeAttr(correction.explanation)}"
                           onclick="window.korectif.scrollToCorrection(${index})"
                      >${escapeHtml(text.substring(charStart, charEnd))}</span>`;

            lastEnd = charEnd;
        });

        // Texte restant
        if (lastEnd < text.length) {
            html += escapeHtml(text.substring(lastEnd));
        }

        correctedText.innerHTML = `<div class="corrected-content">${html}</div>`;
    }

    // ─── Afficher la liste des corrections ───
    function displayCorrections(corrections) {
        if (corrections.length === 0) {
            correctionsList.innerHTML = '<p class="no-corrections">Aucune erreur detectee.</p>';
            return;
        }

        let html = '';
        corrections.forEach((correction, index) => {
            const typeLabel = getTypeLabel(correction.correction_type);
            const typeClass = `type-${correction.correction_type}`;

            html += `
                <div class="correction-card" id="correction-${index}" data-index="${index}">
                    <div class="correction-header">
                        <span class="correction-type ${typeClass}">${typeLabel}</span>
                        <span class="correction-confidence">${Math.round(correction.confidence * 100)}%</span>
                    </div>
                    <div class="correction-body">
                        <div class="correction-original">
                            <span class="label">Erreur :</span>
                            <span class="value error-text">« ${escapeHtml(correction.original)} »</span>
                        </div>
                        ${correction.suggestions.length > 0 ? `
                        <div class="correction-suggestions">
                            <span class="label">Suggestion${correction.suggestions.length > 1 ? 's' : ''} :</span>
                            <div class="suggestions-list">
                                ${correction.suggestions.map(s => 
                                    `<button class="suggestion-btn" onclick="window.korectif.applySuggestion(${index}, '${escapeAttr(s)}')">${escapeHtml(s)}</button>`
                                ).join('')}
                            </div>
                        </div>
                        ` : ''}
                        <div class="correction-explanation">
                            <span class="label">Note :</span>
                            <span class="value">${escapeHtml(correction.explanation)}</span>
                        </div>
                        ${correction.correction_type === 'spelling' && correction.suggestions.length === 0 ? `
                        <div class="correction-actions">
                            <button class="propose-btn" onclick="window.korectif.proposeWord('${escapeAttr(correction.original)}')" title="Proposer ce mot pour le dictionnaire">
                                Ajouter au dictionnaire
                            </button>
                        </div>
                        ` : correction.correction_type === 'spelling' ? `
                        <div class="correction-actions">
                            <button class="propose-btn propose-btn-sm" onclick="window.korectif.proposeWord('${escapeAttr(correction.original)}')" title="Ce mot est correct, l'ajouter au dictionnaire">
                                Mot correct
                            </button>
                        </div>
                        ` : ''}
                    </div>
                </div>
            `;
        });

        correctionsList.innerHTML = html;
    }

    // ─── Appliquer une suggestion ───
    let isApplying = false;

    function applySuggestion(index, suggestion) {
        // Empêcher les clics rapides concurrents
        if (isApplying) return;
        const correction = currentCorrections[index];
        if (!correction) return;

        isApplying = true;

        const text = inputText.value;
        // Normaliser pour travailler avec les mêmes byte offsets que le backend
        const normalizedText = text.replace(/\u2019/g, "'");
        const encoder = new TextEncoder();
        const bytes = encoder.encode(normalizedText);
        const decoder = new TextDecoder();

        const beforeText = decoder.decode(bytes.slice(0, correction.start));
        const afterText = decoder.decode(bytes.slice(correction.end));

        inputText.value = beforeText + suggestion + afterText;
        // Invalider immédiatement les corrections pour empêcher d'autres clics
        currentCorrections = [];
        updateStats();
        checkText().finally(() => {
            isApplying = false;
        });
    }

    // ─── Scroller vers une correction ───
    function scrollToCorrection(index) {
        const card = document.getElementById(`correction-${index}`);
        if (card) {
            card.scrollIntoView({ behavior: 'smooth', block: 'center' });
            card.classList.add('highlight');
            setTimeout(() => card.classList.remove('highlight'), 2000);
        }
    }

    // ─── Utilitaires ───
    function clearCorrections() {
        currentCorrections = [];
        correctionsList.innerHTML = '<p class="no-corrections">Aucune correction.</p>';
        correctionsCount.textContent = '0';
        errorCount.textContent = '0 err.';
        errorCount.classList.remove('has-errors');
    }

    function updateErrorCount(count) {
        correctionsCount.textContent = count;
        errorCount.textContent = `${count} err.`;
        if (count > 0) {
            errorCount.classList.add('has-errors');
        } else {
            errorCount.classList.remove('has-errors');
        }
    }

    function getTypeLabel(type) {
        const labels = {
            'spelling': 'Orthographe',
            'grammar': 'Grammaire',
            'typography': 'Typographie',
            'agreement': 'Accord',
            'conjugation': 'Conjugaison',
            'common_mistake': 'Erreur courante'
        };
        return labels[type] || type;
    }

    function escapeHtml(str) {
        const div = document.createElement('div');
        div.textContent = str;
        return div.innerHTML;
    }

    function escapeAttr(str) {
        return str.replace(/'/g, "\\'").replace(/"/g, '&quot;');
    }

    // ─── Copier dans le presse-papiers ───
    async function copyToClipboard(text, btnId) {
        if (!text || text.trim() === '') return;
        try {
            await navigator.clipboard.writeText(text);
            const btn = document.getElementById(btnId);
            const original = btn.textContent;
            btn.textContent = 'Copie !';
            btn.classList.add('copied');
            setTimeout(() => {
                btn.textContent = original;
                btn.classList.remove('copied');
            }, 1500);
        } catch (e) {
            console.warn('Copie impossible:', e);
        }
    }

    // ─── Proposer un mot pour le dictionnaire ───
    async function proposeWord(word) {
        try {
            const response = await fetch('/api/words/propose', {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ word: word })
            });
            const data = await response.json();
            if (response.ok) {
                showToast(`"${word}" propose pour le dictionnaire.`);
                // Relancer la vérification pour que le mot ne soit plus souligné
                checkText();
            } else {
                showToast(data.error || 'Erreur inconnue', true);
            }
        } catch (e) {
            showToast('Impossible de proposer le mot.', true);
        }
    }

    // ─── Toast notification ───
    function showToast(message, isError = false) {
        let toast = document.getElementById('korectif-toast');
        if (!toast) {
            toast = document.createElement('div');
            toast.id = 'korectif-toast';
            document.body.appendChild(toast);
        }
        toast.textContent = message;
        toast.className = 'toast' + (isError ? ' toast-error' : ' toast-success');
        toast.classList.add('toast-visible');
        setTimeout(() => toast.classList.remove('toast-visible'), 2500);
    }

    // ─── API globale ───
    window.korectif = {
        applySuggestion,
        scrollToCorrection,
        proposeWord
    };

    // ─── Démarrage ───
    init();
})();
