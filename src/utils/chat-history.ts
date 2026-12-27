import { saveChatHistory } from './database'

// Each conversation owns its own write queue and database row. A reset can
// start another conversation even while this one's first INSERT is pending.
export function createHistoryWriter(onFailure: () => void) {
  let id: number | undefined
  let firstQuestion: string | undefined
  let response = ''
  let tail = Promise.resolve()

  return function append(question: string, answer: string, model: string) {
    firstQuestion ??= question
    // Append only the new turn. Each queued write captures an immutable string,
    // never a reference to the live conversation or its Vue proxies.
    if (response) response += '\n\n'
    response += 'Q: ' + question + '\n\nA: ' + answer
    const snapshot = { content: firstQuestion, response, model, timestamp: new Date().toISOString() }
    tail = tail.then(async () => {
      id = await saveChatHistory({ ...snapshot, id })
    }).catch(onFailure)
  }
}
